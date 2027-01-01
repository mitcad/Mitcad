// SPDX-License-Identifier: MIT
#pragma once

// The body of port tests 4384 and 7991, the whole mirrored design of a cloud
// report, built as the OCCT lab's case
// 4316-shell-rounded-outside-whole-mirrored-body builds it: a profile in z = 0
// (x -17.45..17.45 from y = 0 up to y = 26.82, its top an arc of 32 about the
// origin) turned a quarter turn about the x axis, on along an arc of 85.69 about
// a parallel axis, and a third piece (the profile from y = 12) turned about a
// tighter axis (the sweep's tight end, its top a spindle: the arc's circle
// crosses that axis). The part below z = 0 is cut away, both sides are cut 15
// degrees in about their feet at x = +-17.45, and a dome of 30 about the origin
// (a quarter disc revolved a full turn) is joined.

#include <cmath>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace port {
namespace domed_sweep {

inline constexpr double kTop = 32.0;                          // the profile's top arc
inline constexpr double kSide = 17.449568045995118;           // the sides' feet, +-x
inline constexpr double kHeight = 26.823731563826204;         // the profile's corners, y
inline constexpr double kArcCentre = -53.69267318488112;      // the sweep's arc, z of its axis
inline constexpr double kArcRadius = 85.69267318488112;       // the sweep's arc
inline constexpr double kTightCentre = -37.850021881593904;   // the tight end's axis, y
inline constexpr double kJoinY = -49.373383634607485;         // where the pieces meet
inline constexpr double kJoinZ = 16.34662454175742;

inline double radians(double degrees) {
  return degrees * test::kPi / 180.0;
}

inline TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

inline TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return operation.Shape();
}

inline TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse operation(a, b);
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return operation.Shape();
}

inline TopoDS_Shape turned(const TopoDS_Shape& shape, const gp_Pnt& at, const gp_Dir& axis, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(at, axis), radians(degrees));
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

inline TopoDS_Shape revolved(const TopoDS_Shape& shape, const gp_Pnt& at, const gp_Dir& axis, double degrees) {
  if (shape.IsNull()) {
    return TopoDS_Shape();
  }
  BRepPrimAPI_MakeRevol revol(shape, gp_Ax1(at, axis), radians(degrees));
  return revol.IsDone() ? revol.Shape() : TopoDS_Shape();
}

// The profile in z = 0: x -17.45..17.45 from y = low up to the corners at
// y = 26.82, its top the arc of 32 about the origin through (0, 32).
inline TopoDS_Shape profile(double low) {
  const gp_Pnt v0(-kSide, low, 0.0);
  const gp_Pnt v1(kSide, low, 0.0);
  const gp_Pnt v2(kSide, kHeight, 0.0);
  const gp_Pnt v3(-kSide, kHeight, 0.0);
  const double from = std::atan2(kHeight, kSide);
  const gp_Circ top(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kTop);
  const GC_MakeArcOfCircle arc(top, from, test::kPi - from, true);
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(v0, v1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v1, v2).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc.Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(v3, v0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

// The whole mirrored body (see above); null where a step fails.
inline TopoDS_Shape whole() {
  const gp_Dir x(1.0, 0.0, 0.0);
  const double along = std::asin(-kJoinY / kArcRadius) * 180.0 / test::kPi;
  const double tight = 180.0 - std::atan2(kJoinZ, kJoinY - kTightCentre) * 180.0 / test::kPi;
  const TopoDS_Shape start = profile(0.0);
  if (start.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape first = revolved(start, gp_Pnt(0.0, 0.0, 0.0), x, 90.0);
  const TopoDS_Shape upright = turned(start, gp_Pnt(0.0, 0.0, 0.0), x, 90.0);
  const TopoDS_Shape second = revolved(upright, gp_Pnt(0.0, 0.0, kArcCentre), x, along);
  const TopoDS_Shape narrow = profile(12.0);
  if (narrow.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape moved = turned(turned(narrow, gp_Pnt(0.0, 0.0, 0.0), x, 90.0), gp_Pnt(0.0, 0.0, kArcCentre), x,
                                    along);
  const TopoDS_Shape third = revolved(moved, gp_Pnt(0.0, kTightCentre, 0.0), x, tight);
  const TopoDS_Shape swept = fused(fused(first, second), third);
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, -100.0), 200.0, 200.0, 100.0).Shape();
  const TopoDS_Shape flat = unified(cut(swept, below));
  const TopoDS_Shape past_plus =
      turned(BRepPrimAPI_MakeBox(gp_Pnt(kSide, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(), gp_Pnt(kSide, 0.0, 0.0),
             gp_Dir(0.0, 1.0, 0.0), -15.0);
  const TopoDS_Shape past_minus =
      turned(BRepPrimAPI_MakeBox(gp_Pnt(-kSide - 200.0, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(),
             gp_Pnt(-kSide, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), 15.0);
  const TopoDS_Shape kept = unified(cut(unified(cut(flat, past_plus)), past_minus));
  const gp_Pnt p0(0.0, 0.0, 0.0);
  const gp_Pnt p1(0.0, 30.0, 0.0);
  const gp_Pnt p2(0.0, 0.0, 30.0);
  const gp_Circ dome(gp_Ax2(p0, x, gp_Dir(0.0, 1.0, 0.0)), 30.0);
  const GC_MakeArcOfCircle arc(dome, 0.0, 0.5 * test::kPi, true);
  if (kept.IsNull() || !arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(p0, p1).Edge(), BRepBuilderAPI_MakeEdge(arc.Value()).Edge(),
                               BRepBuilderAPI_MakeEdge(p2, p0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return unified(fused(kept, revolved(disc, p0, gp_Dir(0.0, 0.0, -1.0), 360.0)));
}

// Whether the face is the body's flat bottom in z = 0.
inline bool at_bottom(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0.0, y1 = 0.0, z1 = 0.0, x2 = 0.0, y2 = 0.0, z2 = 0.0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1) < 1e-3 && std::abs(z2) < 1e-3;
}

} // namespace domed_sweep
} // namespace port
