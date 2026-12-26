// SPDX-License-Identifier: MIT
// Port patch 2858: two stripes meeting at a vertex on their common face
// where both contact lines are periodic meet at the intersection of those
// lines nearest to the vertex, whichever stripe comes first (mitcad#2858,
// GitHub mitcad/Mitcad#912).
//
// The reported case with OCCT's chamfer alone: the prism (10) of an outline
// of a line from (-9, -9) to (14, -8), an arc of radius 12 about (14, 4)
// from (14, -8) round to (2, 4) (270 degrees), an arc of radius 5 about
// (-3, 4) from (2, 4) to (0, 0), touching the first arc tangentially, and an
// arc of radius 9 about (0, -9) from (0, 0) to (-9, -9). Its four bottom
// edges chamfered 1: OCCT runs the line's contour on over the two arcs
// beside it, so two contours meet at (0, 0), a reflex corner where the
// convex arc of radius 9 meets the concave arc of radius 5. Their contact
// circles on the bottom face (radii 8 and 6) cross twice, 1.05 and 4.25
// from the vertex, and both stripes are extended about a radian past it.
// Before the patch, when the stripe of the radius 5 arc came first (the
// line or the radius 12 arc added first), the far crossing was taken and
// the bevel along the arc of radius 9 got a self-intersecting wire; added
// in another order the same edges built cleanly. Now every order of the
// four edges gives the same valid solid, the exact chamfer's volume, as do
// the line and the arc of radius 9 alone in either order.

#include <array>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight  = 10.0;
constexpr double kChamfer = 1.0;

struct Prism {
  TopoDS_Shape body;
  // The bottom edges: the line, the arcs of radius 12, 5 and 9.
  std::array<TopoDS_Edge, 4> bottom;
};

gp_Circ circle(double cx, double cy, double radius) {
  return gp_Circ(gp_Ax2(gp_Pnt(cx, cy, 0.0), gp::DZ()), radius);
}

// The bottom edge of the body whose middle lies at `p`; null unless there
// is one.
TopoDS_Edge edge_at(const TopoDS_Shape& body, const gp_Pnt& p) {
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&p](const gp_Pnt& m) { return m.Distance(p) < 1e-6; });
  return edges.size() == 1 ? edges.front() : TopoDS_Edge();
}

Prism prism() {
  const double            pi = test::kPi;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-9.0, -9.0, 0.0), gp_Pnt(14.0, -8.0, 0.0)).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(14.0, 4.0, 12.0), -0.5 * pi, pi).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(-3.0, 4.0, 5.0), std::atan2(-4.0, 3.0), 0.0).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(0.0, -9.0, 9.0), 0.5 * pi, pi).Edge());
  CHECK(outline.IsDone());
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
  // The edges' middles: the line's, and each arc's at the middle angle.
  const auto on = [](double cx, double cy, double r, double angle) {
    return gp_Pnt(cx + r * std::cos(angle), cy + r * std::sin(angle), 0.0);
  };
  return {body,
          {edge_at(body, gp_Pnt(2.5, -8.5, 0.0)), edge_at(body, on(14.0, 4.0, 12.0, 0.25 * pi)),
           edge_at(body, on(-3.0, 4.0, 5.0, 0.5 * std::atan2(-4.0, 3.0))),
           edge_at(body, on(0.0, -9.0, 9.0, 0.75 * pi))}};
}

// The edges chamfered in this order: two contours, the line's and the
// radius 9 arc's.
TopoDS_Shape chamfered_in_order(const Prism& p, const std::vector<int>& order) {
  BRepFilletAPI_MakeChamfer chamfer(p.body);
  for (const int k : order) {
    chamfer.Add(kChamfer, p.bottom[static_cast<std::size_t>(k)]);
  }
  CHECK(chamfer.NbContours() == 2);
  return port::built(chamfer, "chamfer");
}

// Every order of the four bottom edges that differs: the line and the arcs
// of radius 12 and 5 are one contour, begun at whichever comes first, before
// or after the arc of radius 9. Each one valid solid of ten faces and the
// volume of the prism less its mitred bevels, 5630.137031 (integrated).
void test_start_face_chamfer_in_every_order() {
  const Prism p = prism();
  for (const TopoDS_Edge& edge : p.bottom) {
    CHECK(!edge.IsNull());
    if (edge.IsNull()) {
      return;
    }
  }
  const std::vector<std::vector<int>> orders = {{0, 1, 2, 3}, {1, 0, 2, 3}, {2, 0, 1, 3},
                                                {3, 0, 1, 2}, {3, 1, 0, 2}, {3, 2, 0, 1}};
  for (const std::vector<int>& order : orders) {
    const TopoDS_Shape result = chamfered_in_order(p, order);
    const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
    if (!ok) {
      std::printf("order %d %d %d %d: not a valid solid\n", order[0], order[1], order[2], order[3]);
    }
    CHECK(ok);
    if (ok) {
      CHECK(port::count_of(result, TopAbs_FACE) == 10);
      const double volume = port::volume_of(result);
      std::printf("order %d %d %d %d: volume %.6f\n", order[0], order[1], order[2], order[3], volume);
      CHECK_NEAR(volume, 5630.137031);
    }
  }
}

// The line and the arc of radius 9 alone, in both orders: the line's
// contour runs on over the arcs of radius 12 and 5 to (0, 0), where it meets
// the arc's contour; valid and the same.
void test_line_and_arc_in_both_orders() {
  const Prism p = prism();
  if (p.bottom[0].IsNull() || p.bottom[3].IsNull()) {
    CHECK(false);
    return;
  }
  const TopoDS_Shape line_first = chamfered_in_order(p, {0, 3});
  const TopoDS_Shape arc_first  = chamfered_in_order(p, {3, 0});
  CHECK(port::valid(line_first));
  CHECK(port::valid(arc_first));
  if (port::valid(line_first) && port::valid(arc_first)) {
    CHECK(std::abs(port::volume_of(line_first) - port::volume_of(arc_first)) <= 1e-6 * port::volume_of(arc_first));
  }
}

} // namespace

MITCAD_PORT_TEST("2858", test_start_face_chamfer_in_every_order);
MITCAD_PORT_TEST("2858", test_line_and_arc_in_both_orders);
