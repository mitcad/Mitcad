// SPDX-License-Identifier: MIT
// Port patch 5647: a chamfer ending where its edge meets a hairline slit
// (mitcad#5647).
//
// A block 120 x 120 x 30 with a half-ring slit 0.0002 wide (radii 20 and
// 20.0002 about the block's axis, the half at y < 0, from z 10 up through
// the top: the top face goes on round the slit's ends) and a pocket 10 deep,
// a circle of radius 12 about (0, -15) cut off at y = -10, whose rim crosses
// the slit twice. The rim's arcs inside the slit chamfered with 2.5 as
// MitCad chamfers. Each ends where the pocket's wall meets the slit's inner
// wall; there the chamfer's contact on the top lies past the slit, on the
// top face's far side, up to where the walk split the chamfer as that
// contact crossed the slit's mouth. Without the patch such an end is
// refused ("the bevel runs on past the wall of the cut it ends at"); with
// it the end piece is cut by the slit's wall into a triangle up to where
// the next piece's contact meets the slit, its end a point. The result is
// the block less the chamfer's wedge (the triangle 2.5 x 2.5 at the rim
// turned about the pocket's axis) inside the slit's inner wall and beyond
// the pocket's straight wall, within 0.01 mm^3.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <NCollection_Map.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSize = 2.5;    // the chamfer's
constexpr double kSlit = 0.0002; // the slit's width
constexpr double kRing = 20.0;   // the slit's inner radius
constexpr double kHole = 12.0;   // the pocket's radius
constexpr double kTop  = 30.0;

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut op(a, b);
  return op.IsDone() ? op.Shape() : TopoDS_Shape();
}

TopoDS_Shape common(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Common op(a, b);
  return op.IsDone() ? op.Shape() : TopoDS_Shape();
}

// The block with the slit and the pocket.
TopoDS_Shape slit_block() {
  const TopoDS_Shape outer =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 10.0), gp::DZ()), kRing + kSlit, 21.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 10.0), gp::DZ()), kRing, 21.0).Shape();
  const TopoDS_Shape half  = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, 9.0), 60.0, 30.0, 23.0).Shape();
  const TopoDS_Shape slit  = common(cut(outer, inner), half);
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, 0.0), 120.0, 120.0, kTop).Shape();
  // (The pocket's cylinder with its seam toward +y, in the part cut off.)
  const TopoDS_Shape round =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -15.0, 20.0), gp::DZ(), gp::DY()), kHole, 11.0).Shape();
  const TopoDS_Shape keep   = BRepPrimAPI_MakeBox(gp_Pnt(-13.0, -28.0, 19.0), 26.0, 18.0, 13.0).Shape();
  const TopoDS_Shape pocket = common(round, keep);
  if (slit.IsNull() || pocket.IsNull()) {
    return TopoDS_Shape();
  }
  return cut(cut(block, slit), pocket);
}

// The rim's arcs inside the slit: on the top, off the straight wall at
// y = -10, nearer the block's axis than the slit; x > 0 for the right one.
std::vector<TopoDS_Edge> inner_arcs(const TopoDS_Shape& body, int side) {
  return port::edges_where(body, [side](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1.0e-6 && std::abs(p.X()) < kHole + 0.1 && p.Y() < -10.1 && p.Y() > -15.6
           && std::hypot(p.X(), p.Y()) < kRing && (side == 0 || (side > 0) == (p.X() > 0.0));
  });
}

// The edges chamfered with kSize as MitCad chamfers.
TopoDS_Shape chamfered_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& edge : edges) {
    selected.Add(edge);
  }
  chamfer.StopChainsAtTurns(selected);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kSize, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The exact result: the block less the chamfer's wedge round the pocket's
// rim inside the slit's inner wall, beyond the straight wall, on the side.
TopoDS_Shape expected(const TopoDS_Shape& body, int side) {
  BRepBuilderAPI_MakePolygon triangle;
  triangle.Add(gp_Pnt(0.0, -15.0 + kHole, kTop));
  triangle.Add(gp_Pnt(0.0, -15.0 + kHole + kSize, kTop));
  triangle.Add(gp_Pnt(0.0, -15.0 + kHole, kTop - kSize));
  triangle.Close();
  const TopoDS_Face  face  = BRepBuilderAPI_MakeFace(triangle.Wire(), true).Face();
  const TopoDS_Shape wedge = BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, -15.0, 0.0), gp::DZ())).Shape();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, -1.0), 120.0, 50.0, 40.0).Shape();
  const TopoDS_Shape ring  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp::DZ()), kRing, 40.0).Shape();
  TopoDS_Shape       taken = common(common(wedge, below), ring);
  if (side != 0) {
    const TopoDS_Shape half =
      BRepPrimAPI_MakeBox(gp_Pnt(side > 0 ? 0.0 : -60.0, -60.0, -1.0), 60.0, 120.0, 40.0).Shape();
    taken = common(taken, half);
  }
  return taken.IsNull() ? TopoDS_Shape() : cut(body, taken);
}

void test_pocket_rim_chamfer_ending_at_a_ring_slit() {
  const TopoDS_Shape body = slit_block();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double before = port::volume_of(body);
  // Each arc alone (its other end at the straight wall), then both.
  for (const int side : {1, -1, 0}) {
    const std::vector<TopoDS_Edge> arcs = inner_arcs(body, side);
    std::printf("side %d: %zu arcs\n", side, arcs.size());
    CHECK(arcs.size() == (side == 0 ? 2u : 1u));
    if (arcs.empty()) {
      continue;
    }
    const TopoDS_Shape result = chamfered_as_mitcad(body, arcs);
    const TopoDS_Shape exact  = expected(body, side);
    std::printf("  chamfered: %s\n", result.IsNull() ? "not built" : port::valid(result) ? "valid" : "NOT VALID");
    CHECK(port::valid(result));
    CHECK(port::valid(exact));
    if (result.IsNull() || exact.IsNull()) {
      continue;
    }
    const double got  = port::volume_of(result);
    const double want = port::volume_of(exact);
    std::printf("  volume %.6f, exact %.6f (the body %.6f)\n", got, want, before);
    CHECK(want < before - 1.0);
    CHECK(std::abs(got - want) <= 1.0e-2);
    // The same material: neither has any the other lacks.
    const TopoDS_Shape extra   = cut(result, exact);
    const TopoDS_Shape missing = cut(exact, result);
    CHECK(!extra.IsNull() && !missing.IsNull());
    if (!extra.IsNull() && !missing.IsNull()) {
      std::printf("  beyond the exact result %.6f, short of it %.6f\n", port::volume_of(extra),
                  port::volume_of(missing));
      CHECK(port::volume_of(extra) <= 1.0e-2);
      CHECK(port::volume_of(missing) <= 1.0e-2);
    }
  }
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
}

} // namespace

MITCAD_PORT_TEST("5647", test_pocket_rim_chamfer_ending_at_a_ring_slit);
