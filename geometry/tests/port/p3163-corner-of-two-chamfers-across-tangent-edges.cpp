// SPDX-License-Identifier: MIT
// Port patch 3163: the corner of two chamfers across tangent edges
// (mitcad#3163, follow-up of mitcad#3140 and port patch 3038).
//
// A block whose top's outer loop is rounded, then the edges between the top
// and the roundings chamfered across the tangent edge (SetTangentEdges),
// twice as far across the top as down the rounding. Each two chamfers meet
// at a corner of the top: their contacts on the top cross inside it, but
// each one's contact on its rounding reaches the edge between the two
// roundings (the corner's pivot) only past the corner's vertex, where its
// contact on the top has left the top. OCCT took the vertex for an end where
// the bevel vanishes (its faces are tangent there) and walked no further;
// the corner found no pivot and the chamfer failed. Each chamfer is now
// walked on past the vertex over the top's surface up to the pivot.
//
// The whole loop takes away each edge's section (between the bevel's chord,
// the top and the rounding's arc) along the edge between the mitre planes of
// its corners: the section's area times the top edge's length plus twice
// the distance of the section's centroid outwards from the edge.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// A block of lx by ly by h on z = 0, its top's outer loop rounded with r.
TopoDS_Shape rounded_block(double lx, double ly, double h, double r) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-lx / 2.0, -ly / 2.0, 0.0), lx, ly, h).Shape();
  return port::rounded(box, port::edges_where(box, [h](const gp_Pnt& m) { return std::abs(m.Z() - h) < 1e-6; }), r);
}

// The planar face of `shape` in the plane z = `z`.
TopoDS_Face top_of(const TopoDS_Shape& shape, double z) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - z) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The edges of the top face (each between the top and a rounding).
std::vector<TopoDS_Edge> top_edges(const TopoDS_Face& top) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer it(top, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(TopoDS::Edge(it.Current()));
  }
  return edges;
}

// The edges chamfered d1 across the top and d2 down the rounding, with
// tangent edges taken; a null shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, const TopoDS_Face& top,
                       double d1, double d2) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    chamfer.Add(d1, d2, edge, top);
  }
  return port::built(chamfer, "chamfer");
}

// What the chamfer of the whole loop takes away (see above).
double loop_taken(double lx, double ly, double r, double d1, double d2) {
  const double turn     = 2.0 * std::asin(d2 / (2.0 * r)); // the chord's arc on the rounding
  const double drop     = r - r * std::cos(turn);
  const double triangle = 0.5 * d1 * drop;
  const double u_tri    = (-d1 + r * std::sin(turn)) / 3.0;
  const double segment  = r * r / 2.0 * (turn - std::sin(turn));
  const double u_seg    = 4.0 * r * std::pow(std::sin(turn / 2.0), 4) / (3.0 * (turn - std::sin(turn)));
  const double area     = triangle + segment;
  const double centroid = (triangle * u_tri + segment * u_seg) / area;
  return area * (2.0 * (lx - 2.0 * r) + 2.0 * (ly - 2.0 * r) + 8.0 * centroid);
}

void check_loop(const char* what, double lx, double ly, double h, double r, double d1, double d2) {
  const TopoDS_Shape body = rounded_block(lx, ly, h, r);
  CHECK(!body.IsNull() && port::valid(body));
  const TopoDS_Face top = body.IsNull() ? TopoDS_Face() : top_of(body, h);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = top_edges(top);
  CHECK(edges.size() == 4);
  const TopoDS_Shape result = chamfered(body, edges, top, d1, d2);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double taken    = port::volume_of(body) - port::volume_of(result);
  const double expected = loop_taken(lx, ly, r, d1, d2);
  std::printf("%s: took %.6f, expected %.6f\n", what, taken, expected);
  CHECK(std::abs(taken - expected) <= 1e-5 * expected);
}

// A block of 60 by 40 by 25 rounded 2, chamfered 4 and 2 (425.242288).
void test_block_loop() {
  check_loop("block", 60.0, 40.0, 25.0, 2.0, 4.0, 2.0);
}

// A shim of 4 by 3 by 2 rounded 0.15, chamfered 0.3 and 0.15; a plate of
// 1000 by 200 by 1 rounded 0.2, chamfered 0.4 and 0.2.
void test_shim_and_plate_loops() {
  check_loop("shim", 4.0, 3.0, 2.0, 0.15, 0.3, 0.15);
  check_loop("plate", 1000.0, 200.0, 1.0, 0.2, 0.4, 0.2);
}

// Two adjacent edges of the block's top: one valid solid.
void test_block_two_edges() {
  const TopoDS_Shape body = rounded_block(60.0, 40.0, 25.0, 2.0);
  const TopoDS_Face  top  = body.IsNull() ? TopoDS_Face() : top_of(body, 25.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  std::vector<TopoDS_Edge> edges = top_edges(top);
  CHECK(edges.size() == 4);
  if (edges.size() != 4) {
    return;
  }
  // (Two edges of the top that share a vertex.)
  std::vector<TopoDS_Edge> two{edges[0]};
  for (std::size_t i = 1; i < edges.size() && two.size() < 2; ++i) {
    TopoDS_Vertex a0, a1, b0, b1;
    TopExp::Vertices(edges[0], a0, a1);
    TopExp::Vertices(edges[i], b0, b1);
    if (a0.IsSame(b0) || a0.IsSame(b1) || a1.IsSame(b0) || a1.IsSame(b1)) {
      two.push_back(edges[i]);
    }
  }
  CHECK(two.size() == 2);
  const TopoDS_Shape result = chamfered(body, two, top, 4.0, 2.0);
  CHECK(!result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
}

} // namespace

MITCAD_PORT_TEST("3163", test_block_loop);
MITCAD_PORT_TEST("3163", test_shim_and_plate_loops);
MITCAD_PORT_TEST("3163", test_block_two_edges);
