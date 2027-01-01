// SPDX-License-Identifier: MIT
#pragma once

// The bodies of port tests 8280 and 8281: bent pipes that rise side by side
// from a half circle about Z and bend outwards by a quarter turn, the first at
// half a turn and the others its copies, turned back about Z. Their feet lie in
// one plane, neighbours a little less apart than they are thick, so that a thin
// piece of each lies in the other up to a little above the feet.

#include <cmath>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace port {
namespace ribs {

inline constexpr double kHalfTurn = 3.14159265358979323846;
inline constexpr int    kRibs     = 12; // over half a turn

struct Size {
  double foot; // the radius of the half circle
  double pipe; // the pipes' own
  double bend; // the radius of their bend
};

// The feet of neighbours stand 0.0996 apart: they overlap by 0.0004.
inline constexpr Size kSmall{0.35, 0.05, 2.3};

// A disc of radius r about `at`, square to `along`, turned about `axis`: a bent
// pipe whose seam starts in the direction `seam` from `at`.
inline TopoDS_Shape bent(const gp_Pnt& at, const gp_Dir& along, const gp_Dir& seam, double r, const gp_Ax1& axis,
                         double angle) {
  const gp_Circ     circle(gp_Ax2(at, along, seam), r);
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(circle).Edge();
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(disc, axis, angle).Shape();
}

// The pipe k, its seam on the inner side of its bend (1) or on the outer (-1).
inline TopoDS_Shape rib(const Size& size, double seam, int k) {
  const TopoDS_Shape first =
    bent(gp_Pnt(-size.foot, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-seam, 0.0, 0.0), size.pipe,
         gp_Ax1(gp_Pnt(-size.foot - size.bend, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0)), 0.5 * kHalfTurn);
  if (k == 0) {
    return first;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), -kHalfTurn * k / (kRibs - 1));
  return BRepBuilderAPI_Transform(first, turn, true).Shape();
}

} // namespace ribs
} // namespace port
