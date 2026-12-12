// SPDX-License-Identifier: MIT
// A rounding whose chain ends where an earlier rounding was rolled on past
// its own end (port patch 4353, mitcad#4353), on a body built by MitCad's
// own extrusions and join.
//
// The body of geometry.fillet_bar_through_wall_end (port patch 4314): a
// block behind the wall y = 0 whose underside B is z = -6 up to x = 5, then
// a plane S rising to z = -5 at x = 32, joined with a bar 9 wide with
// rounded long edges running slantwise out through the wall. The wall's
// concave edges with the bar's side towards +x are rounded with 3 (R): its
// contact leaves the wall across the wall's edge with S short of the
// chain's end, and the rounding rolls on over the wall's plane past the end
// and is cut by S's plane and B's (patch 4314). R's stripe and the piece
// rolled on past its end are two faces there, and S's edge with B is split
// where the wall's corner was, short of the vertex where S, B and R's end
// meet.
//
// Then S's edges with the wall and with R's end, one tangent chain ending
// at that vertex, are rounded with 5, as mitcad#4304's design does after
// its Fillet44. The blend runs on past the vertex: its contact on S ends on
// S's edge with B, the other on R's middle face's edge with the bar's side;
// neither edge holds the vertex, nor does R's middle face. Before the
// patch, the faces at the end were looked for round the vertex along a face
// that does not hold it, and the build failed ("the max number of faces
// reached"); with it they are found along the blend's cut (B, R's end
// piece, the bar's rounding, the bar's side).
//
// Checks: one valid solid; the corner at the wall above the crease removed,
// the block behind the contact on S and the crease behind it kept; the
// volume removed as the geometry kernel's own rounding of the same body
// (the OCCT lab's case 4353-synthetic-chain-past-a-rolled-on-end).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/tangent_chain.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The volume the second rounding removes: the geometry kernel's own
// rounding of the same body in the OCCT lab.
constexpr double kRemoved = 147.03;

const gp_Dir kAlong(-0.2824, -0.9593, 0.0);
const gp_Dir kSide(0.9593, -0.2824, 0.0);

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// The block: its outline on the plane y = 0 (x across, z up), extruded 20
// along +y.
ShapePtr block() {
  Region region;
  region.name = "r{l1,l2,l3,l4,l5}";
  region.loops.push_back(Loop{{line("l1", -20.0, -6.0, 5.0, -6.0), line("l2", 5.0, -6.0, 32.0, -5.0),
                               line("l3", 32.0, -5.0, 32.0, 25.0), line("l4", 32.0, 25.0, -20.0, 25.0),
                               line("l5", -20.0, 25.0, -20.0, -6.0)}});
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = gp_Dir(0.0, 1.0, 0.0);
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 20.0;
  return extrude(spec);
}

// The bar: its section (9 wide, z -6 to 21, the corners rounded with 4)
// extruded 30 along its direction from 16 behind the wall.
ShapePtr bar() {
  const double q = 0.5 * kPi;
  Region region;
  region.name = "r{b1,b2,b3,b4,b5,b6,b7,b8}";
  region.loops.push_back(Loop{{line("b1", -0.5, -6.0, 0.5, -6.0), arc("b2", 0.5, -2.0, 4.0, -q, 0.0),
                               line("b3", 4.5, -2.0, 4.5, 17.0), arc("b4", 0.5, 17.0, 4.0, 0.0, q),
                               line("b5", 0.5, 21.0, -0.5, 21.0), arc("b6", -0.5, 17.0, 4.0, q, 2.0 * q),
                               line("b7", -4.5, 17.0, -4.5, -2.0), arc("b8", -0.5, -2.0, 4.0, 2.0 * q, 3.0 * q)}});
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(gp_Pnt(1.56 + 0.5 * 0.9593, 0.5 * 0.2824, 0.0).XYZ() - 16.0 * kAlong.XYZ());
  spec.frame.x_axis = kSide;
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = kAlong;
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 30.0;
  return extrude(spec);
}

// The edges where the wall (y = 0) meets the bar's side towards +x.
std::vector<std::string> wall_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    bool on_wall = true;
    double xmin = 1e9;
    double xmax = -1e9;
    double zmin = 1e9;
    double zmax = -1e9;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt p =
        curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      on_wall = on_wall && std::abs(p.Y()) < 1e-6;
      xmin = std::min(xmin, p.X());
      xmax = std::max(xmax, p.X());
      zmin = std::min(zmin, p.Z());
      zmax = std::max(zmax, p.Z());
    }
    if (on_wall && xmin > 0.5 && xmax < 9.5 && zmax - zmin > 1e-3) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// The edge of `body` whose ends lie within 1e-3 of `a` and `b`, or "".
std::string edge_between(const Shape& body, const gp_Pnt& a, const gp_Pnt& b) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    TopoDS_Vertex v1, v2;
    TopExp::Vertices(edge, v1, v2);
    if (v1.IsNull() || v2.IsNull()) {
      continue;
    }
    const gp_Pnt p1 = BRep_Tool::Pnt(v1);
    const gp_Pnt p2 = BRep_Tool::Pnt(v2);
    if ((p1.Distance(a) < 1e-3 && p2.Distance(b) < 1e-3) || (p1.Distance(b) < 1e-3 && p2.Distance(a) < 1e-3)) {
      return body.edge_name(e);
    }
  }
  return std::string();
}

// The pieces of S's edge with B (the line x = 5, z = -6) in `shape`: each
// edge with both ends on the line, its ends' y (the larger first). The
// bar's flat bottom (z = -6, |u| <= 0.5 across the bar) crosses the line
// at y 8.43 to 11.97, and the crease is split at the wall's corner too: in
// the OCCT lab's case the pieces run y -0.67 (the vertex where S, B and
// R's end meet) to 0, 0 to 8.43 and 11.97 to 20 before the rounding with
// 5, and 3.86 to 8.43 and 11.97 to 20 after it.
std::vector<std::pair<double, double>> crease_pieces(const TopoDS_Shape& shape) {
  std::vector<std::pair<double, double>> pieces;
  for (TopExp_Explorer ex(shape, TopAbs_EDGE); ex.More(); ex.Next()) {
    TopoDS_Vertex v1, v2;
    TopExp::Vertices(TopoDS::Edge(ex.Current()), v1, v2);
    if (v1.IsNull() || v2.IsNull()) {
      continue;
    }
    const gp_Pnt a = BRep_Tool::Pnt(v1);
    const gp_Pnt b = BRep_Tool::Pnt(v2);
    const bool on_line = std::abs(a.X() - 5.0) < 1e-3 && std::abs(a.Z() + 6.0) < 1e-3 &&
                         std::abs(b.X() - 5.0) < 1e-3 && std::abs(b.Z() + 6.0) < 1e-3;
    if (on_line && std::abs(a.Y() - b.Y()) > 1e-6) {
      pieces.emplace_back(std::max(a.Y(), b.Y()), std::min(a.Y(), b.Y()));
    }
  }
  return pieces;
}

// Whether S's edge with B is still an edge of `shape` across y = 6, past
// where the rounding's contact on S ends on it: the rounding cuts the
// crease near the wall and leaves the rest sharp.
bool crease_past_the_rounding(const TopoDS_Shape& shape) {
  for (const std::pair<double, double>& piece : crease_pieces(shape)) {
    if (piece.first > 6.0 && piece.second < 6.0) {
      return true;
    }
  }
  return false;
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

void test_chain_past_rolled_on_end() {
  const ShapePtr wall = block();
  const ShapePtr beam = bar();
  CHECK(wall != nullptr && beam != nullptr);
  if (!wall || !beam) {
    return;
  }
  const BooleanResult joined = boolean(BooleanOp::Join, {wall.get()}, *beam);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::vector<std::string> edges = wall_edges(*body);
  CHECK(edges.size() == 3);
  if (edges.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F3", *body, edges, 3.0);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  // The chain: S's edge with the wall, from where R's contact leaves the
  // wall to the block's end, and S's edge with R's end, from there to the
  // vertex where S, B and R's end meet (patch 4314's corners).
  const gp_Pnt leaves(7.6956, 0.0, -5.90016);
  const gp_Pnt vertex(5.0, -0.67025, -6.0);
  const std::string along_wall = edge_between(*rounded, leaves, gp_Pnt(32.0, 0.0, -5.0));
  const std::string along_end = edge_between(*rounded, leaves, vertex);
  std::printf("  the chain's edges: %s, %s\n", along_wall.empty() ? "(not found)" : along_wall.c_str(),
              along_end.empty() ? "(not found)" : along_end.c_str());
  CHECK(!along_wall.empty() && !along_end.empty());
  if (along_wall.empty() || along_end.empty()) {
    return;
  }
  // The chain from R's end goes on along the wall, not round the turn into
  // S's edge with B, whose faces meet at 2 degrees (the tangent chains'
  // rule through a fading crease, mitcad#4353).
  // (Every piece of the crease: the bar's bottom splits it.)
  std::vector<int> crease_edges;
  for (int e = 0; e < rounded->edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(rounded->edge(e));
    if (!BRep_Tool::Degenerated(edge) && !crease_pieces(edge).empty()) {
      crease_edges.push_back(e);
    }
  }
  // (The piece from the vertex the chain ends at, which the chain turned
  // into before.)
  bool from_vertex = false;
  for (const std::pair<double, double>& piece : crease_pieces(rounded->occt())) {
    std::printf("  a piece of the crease before the rounding with 5: y %.4f to %.4f\n", piece.second, piece.first);
    from_vertex = from_vertex || std::abs(piece.second - vertex.Y()) < 1e-3;
  }
  CHECK(!crease_edges.empty());
  CHECK(from_vertex);
  const int end_edge = rounded->find_edges(along_end).front();
  const int wall_edge = rounded->find_edges(along_wall).front();
  std::vector<int> chain_of_end;
  for (const std::vector<int>& found : edge_tangent_chains(*rounded)) {
    if (std::find(found.begin(), found.end(), end_edge) != found.end()) {
      chain_of_end = found;
    }
  }
  const auto in_chain = [&](int edge) {
    return std::find(chain_of_end.begin(), chain_of_end.end(), edge) != chain_of_end.end();
  };
  // (The chains are grown from every edge, the crease's pieces too: the
  // rule must not let a piece take the end edge on either.)
  for (const int c : chain_of_end) {
    TopoDS_Vertex v1, v2;
    TopExp::Vertices(TopoDS::Edge(rounded->edge(c)), v1, v2);
    if (!v1.IsNull() && !v2.IsNull()) {
      const gp_Pnt a = BRep_Tool::Pnt(v1);
      const gp_Pnt b = BRep_Tool::Pnt(v2);
      std::printf("  in the chain: (%.4f %.4f %.4f) to (%.4f %.4f %.4f)\n", a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z());
    }
  }
  const bool crease_in_chain = std::any_of(crease_edges.begin(), crease_edges.end(), in_chain);
  std::printf("  the end edge's tangent chain: %zu edges, the wall's edge %d, a piece of the crease %d\n",
              chain_of_end.size(), in_chain(wall_edge) ? 1 : 0, crease_in_chain ? 1 : 0);
  CHECK(in_chain(wall_edge));
  CHECK(!crease_in_chain);
  const std::vector<std::string> chain = {along_wall, along_end};
  const ShapePtr made = fillet("F4", *rounded, chain, 5.0);
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& result = made->occt();
  const double removed = volume_of(rounded->occt()) - volume_of(result);
  const bool corner = inside(result, gp_Pnt(6.2, 0.3, -5.7));
  const bool behind = inside(result, gp_Pnt(6.2, 8.0, -5.7));
  const bool crease = inside(result, gp_Pnt(5.0, 6.0, -5.99));
  std::printf("  rounded with 5: %d faces, removed %.4f (the kernel's %.2f), corner %d, behind %d, crease %d\n",
              count_of(result, TopAbs_FACE), removed, kRemoved, corner ? 1 : 0, behind ? 1 : 0, crease ? 1 : 0);
  CHECK(count_of(result, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  // (S's edge with B left sharp behind the rounding, across y = 6.)
  for (const std::pair<double, double>& piece : crease_pieces(result)) {
    std::printf("  a piece of the crease after it: y %.4f to %.4f\n", piece.second, piece.first);
  }
  const bool sharp_crease = crease_past_the_rounding(result);
  std::printf("  the crease left sharp behind the rounding: %d\n", sharp_crease ? 1 : 0);
  CHECK(!corner);
  CHECK(behind);
  CHECK(crease);
  CHECK(sharp_crease);
  CHECK(std::abs(removed - kRemoved) <= 0.01 * kRemoved);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_chain_past_rolled_on_end) {
  test::guarded("test_chain_past_rolled_on_end", test::test_chain_past_rolled_on_end);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
