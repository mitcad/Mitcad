// SPDX-License-Identifier: MIT
// Port patch 4439: a rounding or bevel ending at a vertex where two
// cut-outs meet at one point is made as at a vertex of its own cut-out's
// three edges (GitHub mitcad/Mitcad#1530).
//
// A block 100 x 60 x 20; seen from the top its diagonals split it into
// four triangles. The triangle from the centre to the side x = 0 is cut
// out from the top down to z = 10, the one to the side x = 100 from the
// bottom up to z = 10. The cut-outs meet only at V = (50, 30, 10), where
// six faces and six sharp edges meet; each cut-out's walls and floor (or
// ceiling) close round V on their own (a fan of three edges). Without the
// patch the corner at V was built for six edges: the top corner edge
// rounded alone crashed in the corner at the end (the segmentation fault
// caught in PerformIntersectionAtEnd), both corner edges failed
// (PerformMoreThreeCorner), the bevels too.
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet with radius 5 and
// BRepFilletAPI_MakeChamfer with distance 5 (and the fillet as MitCad
// builds it, its chains stopped at turns): each cut-out's vertical corner
// edge alone and both, valid, one solid, the volume added the exact one
// (per edge 10 times the section between the walls, 61.93 degrees apart,
// and the arc, 25 (cot a - (pi / 2 - a)) with a = atan(0.6), or the
// bevel's triangle 12.5 sin(2 a)); and the corner edges with the floor and
// ceiling edges at V (three, two or one of a fan), valid, one solid, the
// volume added the sum of the same edges' on a block with that cut-out
// alone (where V has three edges).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <ChFi3d_FilletShape.hxx>
#include <NCollection_Map.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSize = 5.0;

TopoDS_Shape prism(const std::vector<gp_Pnt>& points, double height) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : points) {
    polygon.Add(p);
  }
  polygon.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(polygon.Wire()).Face(), gp_Vec(0.0, 0.0, height)).Shape();
}

TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 100.0, 60.0, 20.0).Shape(); }

TopoDS_Shape top_cut() {
  return prism({gp_Pnt(0.0, 0.0, 10.0), gp_Pnt(0.0, 60.0, 10.0), gp_Pnt(50.0, 30.0, 10.0)}, 10.0);
}

TopoDS_Shape bottom_cut() {
  return prism({gp_Pnt(100.0, 0.0, 0.0), gp_Pnt(100.0, 60.0, 0.0), gp_Pnt(50.0, 30.0, 0.0)}, 10.0);
}

// The block with both cut-outs; with one (`top` or not) alone.
TopoDS_Shape both_cut() { return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(box(), top_cut()).Shape(), bottom_cut()).Shape(); }
TopoDS_Shape one_cut(bool top) { return BRepAlgoAPI_Cut(box(), top ? top_cut() : bottom_cut()).Shape(); }

// The edge of the shape whose middle point is `mid`.
TopoDS_Edge edge_at(const TopoDS_Shape& shape, const gp_Pnt& mid) {
  const std::vector<TopoDS_Edge> found =
      port::edges_where(shape, [&](const gp_Pnt& p) { return p.Distance(mid) < 1e-7; });
  return found.size() == 1 ? found.front() : TopoDS_Edge();
}

std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, const std::vector<gp_Pnt>& mids) {
  std::vector<TopoDS_Edge> edges;
  for (const gp_Pnt& mid : mids) {
    const TopoDS_Edge edge = edge_at(shape, mid);
    CHECK(!edge.IsNull());
    if (edge.IsNull()) {
      return {};
    }
    edges.push_back(edge);
  }
  return edges;
}

// The edges rounded with radius r as MitCad rounds them (Rational
// sections, the chains stopped at turns, carried across notches).
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               maker(body, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(r, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  return port::built(maker, "fillet as MitCad");
}

enum class Op { Rounded, AsMitCad, Bevelled };

TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, Op op) {
  switch (op) {
    case Op::Rounded:
      return port::rounded(body, edges, kSize);
    case Op::AsMitCad:
      return rounded_as_mitcad(body, edges, kSize);
    case Op::Bevelled:
      return port::chamfered(body, edges, kSize);
  }
  return TopoDS_Shape();
}

const char* name_of(Op op) {
  return op == Op::Rounded ? "rounded" : op == Op::AsMitCad ? "rounded as MitCad" : "bevelled";
}

// The volume `op` adds to the body on `edges`; -1 when it fails, is not
// valid or not one solid.
double added_by(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, Op op, const char* what) {
  const TopoDS_Shape made = dressed(body, edges, op);
  const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  std::printf("%s, %s: %s\n", what, name_of(op), made.IsNull() ? "not built" : ok ? "valid" : "not valid");
  CHECK(ok);
  return ok ? port::volume_of(made) - port::volume_of(body) : -1.0;
}

// The volume a rounding (or a bevel) of one corner edge adds.
double per_corner_edge(Op op) {
  const double a = std::atan(0.6);
  return op == Op::Bevelled ? 10.0 * 0.5 * kSize * kSize * std::sin(2.0 * a)
                            : 10.0 * kSize * kSize * (1.0 / std::tan(a) - (0.5 * test::kPi - a));
}

const gp_Pnt kTopCorner(50.0, 30.0, 15.0);
const gp_Pnt kBottomCorner(50.0, 30.0, 5.0);

void test_corner_edges_ending_where_two_cut_outs_meet() {
  const TopoDS_Shape body = both_cut();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  for (const Op op : {Op::Rounded, Op::AsMitCad, Op::Bevelled}) {
    const std::vector<std::vector<gp_Pnt>> sets = {{kTopCorner}, {kBottomCorner}, {kTopCorner, kBottomCorner}};
    for (const std::vector<gp_Pnt>& mids : sets) {
      const std::vector<TopoDS_Edge> edges = edges_at(body, mids);
      if (edges.empty()) {
        continue;
      }
      const char* what = mids.size() == 2 ? "both corner edges" : mids[0].Z() > 10.0 ? "the top corner edge"
                                                                                  : "the bottom corner edge";
      const double added = added_by(body, edges, op, what);
      const double want = static_cast<double>(mids.size()) * per_corner_edge(op);
      std::printf("  added %.6f, exact %.6f\n", added, want);
      CHECK_NEAR_TOL(added, want, 1e-6);
    }
  }
}

void test_each_cut_outs_edges_as_on_a_block_with_it_alone() {
  const TopoDS_Shape body = both_cut();
  const TopoDS_Shape top_alone = one_cut(true);
  const TopoDS_Shape bottom_alone = one_cut(false);
  // The top cut-out's floor edges and the bottom one's ceiling edges at V.
  const gp_Pnt top_floor_a(25.0, 15.0, 10.0);
  const gp_Pnt top_floor_b(25.0, 45.0, 10.0);
  const gp_Pnt bottom_ceiling_a(75.0, 15.0, 10.0);
  const gp_Pnt bottom_ceiling_b(75.0, 45.0, 10.0);
  struct Case {
    const char* what;
    std::vector<gp_Pnt> top;
    std::vector<gp_Pnt> bottom;
  };
  const std::vector<Case> cases = {
      {"the top cut-out's three edges at V", {kTopCorner, top_floor_a, top_floor_b}, {}},
      {"the top corner edge and a floor edge", {kTopCorner, top_floor_a}, {}},
      {"the top cut-out's three edges and the bottom corner edge",
       {kTopCorner, top_floor_a, top_floor_b},
       {kBottomCorner}},
      {"a floor edge and the ceiling edge in line with it", {top_floor_a}, {bottom_ceiling_b}},
      {"all six edges at V", {kTopCorner, top_floor_a, top_floor_b}, {kBottomCorner, bottom_ceiling_a, bottom_ceiling_b}},
  };
  for (const Op op : {Op::Rounded, Op::AsMitCad, Op::Bevelled}) {
    for (const Case& c : cases) {
      double want = 0.0;
      if (!c.top.empty()) {
        want += added_by(top_alone, edges_at(top_alone, c.top), op, "with the top cut-out alone");
      }
      if (!c.bottom.empty()) {
        want += added_by(bottom_alone, edges_at(bottom_alone, c.bottom), op, "with the bottom cut-out alone");
      }
      std::vector<gp_Pnt> mids = c.top;
      mids.insert(mids.end(), c.bottom.begin(), c.bottom.end());
      const std::vector<TopoDS_Edge> edges = edges_at(body, mids);
      if (edges.empty()) {
        continue;
      }
      const double added = added_by(body, edges, op, c.what);
      std::printf("  added %.6f, with each cut-out alone %.6f\n", added, want);
      CHECK(want > 0.0);
      CHECK_NEAR_TOL(added, want, 1e-6);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4439", test_corner_edges_ending_where_two_cut_outs_meet);
MITCAD_PORT_TEST("4439", test_each_cut_outs_edges_as_on_a_block_with_it_alone);
