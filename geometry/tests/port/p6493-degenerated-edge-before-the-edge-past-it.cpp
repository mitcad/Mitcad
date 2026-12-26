// SPDX-License-Identifier: MIT
// Port patch 6493 (mitcad#6493): the merge of two faces keeps a degenerated
// edge in the outline, whichever way the edges at its vertex turn.
//
// ShapeUpgrade_UnifySameDomain walks the merged face's outline from edge to
// edge and took, of the edges that leave a vertex, the one that turns most to
// the left. Where one of them is degenerated, the edge past it could turn
// more: the degenerated edge was left over as a wire of its own, and the face
// was not valid. At the pinched tip of a groove's rounding the turn past it is
// close to half a turn, +pi or -pi by the last digits, so that the rounding
// was one face on Linux and three on Windows (geometry.port.6284,
// geometry.fillet_groove_floor_one_face).
//
// Here the turns are given, not left to a rounding: a surface that runs into
// a point along v = 0 carries two faces, one from the point to v = 1 and one
// from there to v = 2. The outline comes down to the point, crosses the
// degenerated edge and goes up again. The edge going up turns more to the
// left than the degenerated one in the first four outlines, on every
// platform. Every order of the edges in both faces' wires and of the faces in
// the shell is tried, and both orientations of the faces, so that the walk
// starts at each edge.

#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

// S(u, v) = v * C(u), C an arch at z = 2: one point along v = 0.
occ::handle<Geom_BSplineSurface> surface_from_a_point() {
  const gp_Pnt               arch[3] = {gp_Pnt(-1.0, 0.0, 2.0), gp_Pnt(0.0, 1.5, 2.0), gp_Pnt(1.0, 0.0, 2.0)};
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  for (int i = 0; i < 3; ++i) {
    poles.SetValue(i + 1, 1, gp_Pnt(0.0, 0.0, 0.0));
    poles.SetValue(i + 1, 2, gp_Pnt(2.0 * arch[i].X(), 2.0 * arch[i].Y(), 2.0 * arch[i].Z()));
  }
  NCollection_Array1<double> u(1, 2);
  u.SetValue(1, 0.0);
  u.SetValue(2, 1.0);
  NCollection_Array1<double> v(1, 2);
  v.SetValue(1, 0.0);
  v.SetValue(2, 2.0);
  NCollection_Array1<int> mu(1, 2);
  mu.Init(3);
  NCollection_Array1<int> mv(1, 2);
  mv.Init(2);
  return new Geom_BSplineSurface(poles, u, v, mu, mv, 2, 1);
}

struct Corner {
  gp_Pnt2d      at;
  TopoDS_Vertex vertex;
};

Corner corner(const occ::handle<Geom_BSplineSurface>& surface, double u, double v) {
  Corner made;
  made.at = gp_Pnt2d(u, v);
  BRep_Builder().MakeVertex(made.vertex, surface->Value(u, v), Precision::Confusion());
  return made;
}

// The edge along the straight line between two corners in the surface's
// parameters, without a curve in space where it is degenerated.
TopoDS_Edge edge(const occ::handle<Geom_BSplineSurface>& surface, const Corner& from, const Corner& to,
                 bool degenerated = false) {
  const gp_Vec2d                 along(from.at, to.at);
  const occ::handle<Geom2d_Line> line(new Geom2d_Line(from.at, gp_Dir2d(along)));
  BRep_Builder                   builder;
  TopoDS_Edge                    made;
  builder.MakeEdge(made);
  builder.UpdateEdge(made, line, surface, TopLoc_Location(), Precision::Confusion());
  builder.Range(made, 0.0, along.Magnitude());
  builder.Add(made, from.vertex.Oriented(TopAbs_FORWARD));
  builder.Add(made, to.vertex.Oriented(TopAbs_REVERSED));
  if (degenerated) {
    builder.Degenerated(made, true);
  } else {
    CHECK(BRepLib::BuildCurve3d(made, Precision::Confusion()));
  }
  return made;
}

// The face within the edges, the wire's first one edges[first].
TopoDS_Face face(const occ::handle<Geom_BSplineSurface>& surface, const std::vector<TopoDS_Edge>& edges,
                 std::size_t first) {
  BRep_Builder builder;
  TopoDS_Wire  wire;
  builder.MakeWire(wire);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    builder.Add(wire, edges[(first + i) % edges.size()]);
  }
  wire.Closed(true);
  TopoDS_Face made;
  builder.MakeFace(made, surface, Precision::Confusion());
  builder.Add(made, wire);
  return made;
}

// Two faces merged: from (left_top, 1) down to (left, 0), across to
// (right, 0) and up to (right_top, 1), and the strip above, up to v = 2.
void check_outline(const char* what, double left_top, double left, double right, double right_top) {
  const occ::handle<Geom_BSplineSurface> surface = surface_from_a_point();

  Corner tip_left        = corner(surface, left, 0.0);
  Corner tip_right       = tip_left; // one vertex
  tip_right.at           = gp_Pnt2d(right, 0.0);
  const Corner mid_left  = corner(surface, left_top, 1.0);
  const Corner mid_right = corner(surface, right_top, 1.0);
  const Corner top_left  = corner(surface, left_top, 2.0);
  const Corner top_right = corner(surface, right_top, 2.0);

  const TopoDS_Edge              shared = edge(surface, mid_left, mid_right);
  const std::vector<TopoDS_Edge> lower  = {edge(surface, mid_left, tip_left), edge(surface, tip_left, tip_right, true),
                                           edge(surface, tip_right, mid_right), TopoDS::Edge(shared.Reversed())};
  const std::vector<TopoDS_Edge> upper  = {shared, edge(surface, mid_right, top_right),
                                           edge(surface, top_right, top_left), edge(surface, top_left, mid_left)};

  int tried = 0;
  int good  = 0;
  for (std::size_t i = 0; i < lower.size(); ++i) {
    for (std::size_t j = 0; j < upper.size(); ++j) {
      for (int way = 0; way < 4; ++way) {
        TopoDS_Shape faces[2] = {face(surface, lower, i), face(surface, upper, j)};
        if (way >= 2) {
          faces[0].Reverse();
          faces[1].Reverse();
        }
        BRep_Builder builder;
        TopoDS_Shell shell;
        builder.MakeShell(shell);
        builder.Add(shell, faces[way % 2]);
        builder.Add(shell, faces[1 - way % 2]);
        CHECK(port::valid(shell));
        const double area = port::area_of(shell);

        ShapeUpgrade_UnifySameDomain unify(shell, false, true, false);
        unify.SetLinearTolerance(1.0e-6);
        unify.SetAngularTolerance(1.0e-9);
        unify.Build();
        const TopoDS_Shape& merged = unify.Shape();
        const bool          one    = port::count_of(merged, TopAbs_FACE) == 1
                              && port::count_of(merged, TopAbs_WIRE) == 1
                              && port::count_of(merged, TopAbs_EDGE) == 6 && port::valid(merged);
        ++tried;
        if (one) {
          ++good;
          CHECK_NEAR_TOL(port::area_of(merged), area, 1.0e-4);
        } else {
          std::printf("%s, edges from %d and %d, way %d: %d face(s), %d wire(s), %d edges\n", what,
                      static_cast<int>(i), static_cast<int>(j), way, port::count_of(merged, TopAbs_FACE),
                      port::count_of(merged, TopAbs_WIRE), port::count_of(merged, TopAbs_EDGE));
        }
      }
    }
  }
  std::printf("%s: %d of %d are one valid face\n", what, good, tried);
  CHECK(good == tried);
}

void test_degenerated_edge_before_the_edge_past_it() {
  check_outline("coming down slanted", 0.0, 0.2, 1.0, 1.0);
  check_outline("going up slanted", 0.0, 0.0, 0.8, 1.0);
  // The degenerated edge as short as at the reported tip.
  check_outline("a hairline tip", 0.0, 0.5, 0.50002, 1.0);
  check_outline("a hairline tip, nearly there and back", 0.4, 0.5, 0.50002, 0.6);
  // Here the edge going up turns by more than half a turn, to the right.
  check_outline("wider at the point", 0.3, 0.1, 0.9, 0.7);
}

// The patch tells the edge that starts where the wire is from the one past
// the degenerated edge by half that edge's length in 2D. One no longer than
// two parametric confusions goes first (mitcad#6598).
void test_degenerated_edge_at_the_patch_s_limit() {
  const double limit = 2.0 * Precision::PConfusion();
  check_outline("just longer than the limit", 0.0, 0.5, 0.5 + 1.05 * limit, 1.0);
  check_outline("just shorter than the limit", 0.0, 0.5, 0.5 + 0.95 * limit, 1.0);
  check_outline("just longer than the limit, nearly there and back", 0.4, 0.5, 0.5 + 1.05 * limit, 0.6);
  check_outline("just shorter than the limit, nearly there and back", 0.4, 0.5, 0.5 + 0.95 * limit, 0.6);
}

} // namespace

MITCAD_PORT_TEST("6493", test_degenerated_edge_before_the_edge_past_it);
MITCAD_PORT_TEST("6493", test_degenerated_edge_at_the_patch_s_limit);
