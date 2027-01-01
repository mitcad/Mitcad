// SPDX-License-Identifier: MIT
// Port patch 8343: a rim closed by an edge far shorter than its rounding's radius
// (W-343, left red by port test 5169).
//
// A plate 40 x 55 x 16 with a U-shaped pocket through it, smooth all round: quarter
// arcs as cubic Bezier curves and straight sides, as an imported letter's outline is.
// It is closed as such outlines are, not in its first point but `gap` beside it, by a
// straight edge that long; the wall below that edge is a strip as narrow. The rim is
// rounded with 0.4 and 1.0. The chain stops at the short edge on both sides, so that
// edge is a rounding of its own between the chain's two ends.
//
// Where the outline steps sideways, the corners at the short edge's two ends cut its
// contact on the top past each other: the rounding was built all the same, with a face
// of three edges that was open on the top or crossed itself. It is refused now, or valid.
//
// Between two sides in one line its contacts are as long as the edge. Below 0.001 it
// was taken for one that its corners cut to nothing (1640), and dropped, though the
// strip of wall below it was still there.
//
// Beside those: places where the rounding was right and has to stay so, and a short edge
// of 0.03. What a valid one takes away is compared with the rim closed in its first point.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTop = 16.0;

struct Piece {
  gp_Pnt a, b, c, d;
  bool   line;
};

std::vector<Piece> outline() {
  const double       k = 0.55228474983079340;
  std::vector<Piece> all;
  const auto line = [&](double x0, double y0, double x1, double y1) {
    all.push_back({gp_Pnt(x0, y0, 1), gp_Pnt(x0, y0, 1), gp_Pnt(x1, y1, 1), gp_Pnt(x1, y1, 1), true});
  };
  // A quarter of a circle of radius r, from one point and direction to another.
  const auto quarter = [&](double x0, double y0, double ux0, double uy0, double x1, double y1, double ux1, double uy1,
                           double r) {
    all.push_back({gp_Pnt(x0, y0, 1), gp_Pnt(x0 + k * r * ux0, y0 + k * r * uy0, 1),
                   gp_Pnt(x1 - k * r * ux1, y1 - k * r * uy1, 1), gp_Pnt(x1, y1, 1), false});
  };
  line(-8.5, 20, -8.5, 10);
  line(-8.5, 10, -8.5, 0);
  quarter(-8.5, 0, 0, -1, 0, -8.5, 1, 0, 8.5);
  quarter(0, -8.5, 1, 0, 8.5, 0, 0, 1, 8.5);
  line(8.5, 0, 8.5, 20);
  quarter(8.5, 20, 0, 1, 5.5, 23, -1, 0, 3);
  quarter(5.5, 23, -1, 0, 2.5, 20, 0, -1, 3);
  line(2.5, 20, 2.5, 0);
  quarter(2.5, 0, 0, -1, 0, -2.5, -1, 0, 2.5);
  quarter(0, -2.5, -1, 0, -2.5, 0, 0, 1, 2.5);
  line(-2.5, 0, -2.5, 10);
  line(-2.5, 10, -2.5, 20);
  quarter(-2.5, 20, 0, 1, -5.5, 23, -1, 0, 3);
  quarter(-5.5, 23, -1, 0, -8.5, 20, 0, -1, 3);
  return all;
}

// The plate, the pocket's outline started with its piece `start` and ended `gap`
// beside that start, at `degrees` from the x axis; with a gap of 0 closed in its
// first point.
TopoDS_Shape plate(int start, double degrees, double gap) {
  const std::vector<Piece> all = outline();
  const int                n   = static_cast<int>(all.size());
  std::vector<Piece>       run;
  for (int i = 0; i < n; ++i) {
    run.push_back(all[(start + i) % n]);
  }
  const double turn = degrees * test::kPi / 180.0;
  const gp_Vec beside(gap * std::cos(turn), gap * std::sin(turn), 0.0);
  run.back().c.Translate(beside);
  run.back().d.Translate(beside);
  std::vector<TopoDS_Vertex> at;
  for (const Piece& piece : run) {
    at.push_back(BRepBuilderAPI_MakeVertex(piece.a).Vertex());
  }
  at.push_back(gap > 0.0 ? BRepBuilderAPI_MakeVertex(run.back().d).Vertex() : at.front());
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < n; ++i) {
    if (run[i].line) {
      wire.Add(BRepBuilderAPI_MakeEdge(at[i], at[i + 1]).Edge());
      continue;
    }
    NCollection_Array1<gp_Pnt> poles(1, 4);
    poles(1) = run[i].a;
    poles(2) = run[i].b;
    poles(3) = run[i].c;
    poles(4) = run[i].d;
    const occ::handle<Geom_Curve> curve = new Geom_BezierCurve(poles);
    wire.Add(BRepBuilderAPI_MakeEdge(curve, at[i], at[i + 1]).Edge());
  }
  if (gap > 0.0) {
    wire.Add(BRepBuilderAPI_MakeEdge(at[n], at[0]).Edge());
  }
  const TopoDS_Shape pocket =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0, 0, kTop)).Shape();
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), gp_Pnt(20, 35, kTop)).Shape(), pocket).Shape();
}

std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.X()) < 9.0 && p.Y() > -9.0 && p.Y() < 24.0;
  });
}

enum class Want { RefusedOrValid, Valid };

struct At {
  int    start;
  double degrees;
};

void check_rims(const std::vector<At>& places, double gap, double radius, Want want) {
  const TopoDS_Shape closed  = plate(0, 0.0, 0.0);
  const TopoDS_Shape rounded = port::rounded(closed, rim_of(closed), radius);
  CHECK(port::valid(rounded));
  if (rounded.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(closed) - port::volume_of(rounded);
  for (const At& at : places) {
    const TopoDS_Shape             body = plate(at.start, at.degrees, gap);
    const std::vector<TopoDS_Edge> rim  = rim_of(body);
    CHECK(port::valid(body));
    CHECK(rim.size() == 15);
    const TopoDS_Shape made  = port::rounded(body, rim, radius);
    const bool         valid = port::valid(made);
    const double       less  = made.IsNull() ? 0.0 : port::volume_of(body) - port::volume_of(made);
    std::printf("piece %d, %g beside at %.0f degrees, rounded with %.1f: %s, %.5f less, %.5f without the edge\n",
                at.start, gap, at.degrees, radius, made.IsNull() ? "refused" : (valid ? "valid" : "not valid"), less,
                wanted);
    CHECK(made.IsNull() ? want == Want::RefusedOrValid : valid);
    // (The short edge's own rounding, up to a corner of the radius's size.)
    CHECK(!valid || std::abs(less - wanted) <= 1e-3 + gap * radius);
  }
}

void test_corners_cut_past_each_other() {
  check_rims({{0, 135}, {2, 0}, {2, 45}, {4, 0}, {4, 315}}, 2e-5, 0.4, Want::RefusedOrValid);
  check_rims({{5, 180}, {5, 225}, {7, 135}, {10, 225}, {12, 180}}, 2e-5, 0.4, Want::RefusedOrValid);
  check_rims({{0, 135}, {2, 0}, {5, 225}, {12, 225}}, 2e-5, 1.0, Want::RefusedOrValid);
  check_rims({{0, 135}, {4, 0}, {10, 225}}, 1e-3, 0.4, Want::RefusedOrValid);
  // (By 0.00001 to 0.00008 only.)
  check_rims({{9, 45}, {9, 315}}, 9e-5, 0.4, Want::RefusedOrValid);
}

void test_short_edge_between_sides_in_one_line() {
  check_rims({{1, 0}, {1, 45}, {1, 135}, {11, 0}, {11, 180}}, 2e-5, 0.4, Want::Valid);
  check_rims({{1, 0}, {11, 180}}, 2e-5, 1.0, Want::Valid);
  check_rims({{1, 0}, {1, 45}, {1, 135}, {11, 0}, {11, 180}}, 5e-4, 0.4, Want::Valid);
}

void test_rims_that_were_right() {
  check_rims({{0, 0}, {0, 45}, {3, 90}, {3, 135}, {6, 45}, {13, 90}}, 2e-5, 0.4, Want::Valid);
  check_rims({{0, 0}, {1, 0}, {4, 180}, {10, 225}}, 0.03, 0.4, Want::Valid);
}

} // namespace

MITCAD_PORT_TEST("8343", test_corners_cut_past_each_other);
MITCAD_PORT_TEST("8343", test_short_edge_between_sides_in_one_line);
MITCAD_PORT_TEST("8343", test_rims_that_were_right);
