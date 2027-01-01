// SPDX-License-Identifier: MIT
#pragma once

// A bar whose side is one B-spline that goes on past both ends of the full
// turn, as the sides of the reported woven tubes do by a millionth of it: the
// surface's ends lie a little apart, so OCCT does not call it closed, though
// the side has its seam and is closed there. For port patch 8367's test and
// for test_open_seam_merge.cpp (W-367).

#include <cmath>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace past_the_turn {

inline constexpr double kPi     = 3.14159265358979323846;
inline constexpr double kRadius = 1.2;  // mm, the tube's
inline constexpr double kLength = 10.0; // mm, along z
inline constexpr double kTol    = 5.0e-6;
inline constexpr double kPast   = 2.0 * kPi * 1.0e-6; // rad, the reported sides past each end of the full turn

// The tube's side: u round it from the angle 0, v its height; it goes on by `past` rad
// before 0 and after the full turn. With `turned` u and v change places.
inline occ::handle<Geom_BSplineSurface> side(double past, bool turned) {
  double ends[7];
  int    count = 0;
  if (past > 0.0) {
    ends[count++] = -past;
  }
  for (int i = 0; i <= 4; ++i) {
    ends[count++] = 0.5 * kPi * i;
  }
  if (past > 0.0) {
    ends[count++] = 2.0 * kPi + past;
  }
  const int                  arcs = count - 1;
  NCollection_Array2<gp_Pnt> poles(1, 2 * arcs + 1, 1, 2);
  NCollection_Array2<double> weights(1, 2 * arcs + 1, 1, 2);
  for (int i = 0; i <= 2 * arcs; ++i) {
    const double from   = ends[i / 2];
    const double to     = i % 2 != 0 ? ends[i / 2 + 1] : from;
    const double middle = 0.5 * (from + to);
    const double weight = std::cos(0.5 * (to - from));
    for (int j = 1; j <= 2; ++j) {
      poles.SetValue(i + 1, j, gp_Pnt(kRadius / weight * std::cos(middle), kRadius / weight * std::sin(middle),
                                      (j - 1) * kLength));
      weights.SetValue(i + 1, j, weight);
    }
  }
  NCollection_Array1<double> u_knots(1, count), v_knots(1, 2);
  NCollection_Array1<int>    u_mults(1, count), v_mults(1, 2);
  for (int i = 1; i <= count; ++i) {
    u_knots.SetValue(i, ends[i - 1]);
    u_mults.SetValue(i, i == 1 || i == count ? 3 : 2);
  }
  v_knots.SetValue(1, 0.0);
  v_knots.SetValue(2, kLength);
  v_mults.SetValue(1, 2);
  v_mults.SetValue(2, 2);
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, weights, u_knots, v_knots, u_mults, v_mults, 2, 1);
  if (turned) {
    surface->ExchangeUV();
  }
  return surface;
}

// The part of the bar between two heights, its side one face with a seam at the angle 0
inline TopoDS_Shape bar(const occ::handle<Geom_BSplineSurface>& surface, bool turned, double low, double high) {
  const BRep_Builder    builder;
  const TopLoc_Location none;
  const double          turn = 2.0 * kPi;
  const auto line = [&](double angle, double height, bool round) -> occ::handle<Geom2d_Curve> {
    const gp_Pnt2d at = turned ? gp_Pnt2d(height, angle) : gp_Pnt2d(angle, height);
    return new Geom2d_Line(at, round != turned ? gp_Dir2d(1.0, 0.0) : gp_Dir2d(0.0, 1.0));
  };
  TopoDS_Face face;
  builder.MakeFace(face, surface, none, kTol);
  const double  heights[2] = {low, high};
  TopoDS_Vertex corners[2];
  TopoDS_Edge   rims[2];
  for (int i = 0; i < 2; ++i) {
    builder.MakeVertex(corners[i], gp_Pnt(kRadius, 0.0, heights[i]), kTol);
    builder.MakeEdge(rims[i], turned ? surface->UIso(heights[i]) : surface->VIso(heights[i]), kTol);
    builder.UpdateEdge(rims[i], line(0.0, heights[i], true), face, kTol);
    builder.Add(rims[i], corners[i].Oriented(TopAbs_FORWARD));
    builder.Add(rims[i], corners[i].Oriented(TopAbs_REVERSED));
    builder.Range(rims[i], 0.0, turn);
  }
  TopoDS_Edge seam;
  builder.MakeEdge(seam, turned ? surface->VIso(0.0) : surface->UIso(0.0), kTol);
  // Forward the seam stands at the full turn, with u and v changed over at 0
  builder.UpdateEdge(seam, line(turned ? 0.0 : turn, 0.0, false), line(turned ? turn : 0.0, 0.0, false), face, kTol);
  builder.Add(seam, corners[0].Oriented(TopAbs_FORWARD));
  builder.Add(seam, corners[1].Oriented(TopAbs_REVERSED));
  builder.Range(seam, low, high);
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, rims[0].Oriented(TopAbs_FORWARD));
  builder.Add(wire, seam.Oriented(TopAbs_FORWARD));
  builder.Add(wire, rims[1].Oriented(TopAbs_REVERSED));
  builder.Add(wire, seam.Oriented(TopAbs_REVERSED));
  wire.Closed(true);
  builder.Add(face, turned ? wire.Reversed() : wire.Oriented(TopAbs_FORWARD));
  if (turned) {
    face.Reverse();
  }
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  for (int i = 0; i < 2; ++i) {
    TopoDS_Wire rim;
    builder.MakeWire(rim);
    builder.Add(rim, rims[i].Oriented(TopAbs_FORWARD));
    rim.Closed(true);
    const TopoDS_Face cap =
        BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, heights[i]), gp_Dir(0.0, 0.0, 1.0)), rim).Face();
    builder.Add(shell, i == 0 ? cap.Reversed() : cap.Oriented(TopAbs_FORWARD));
  }
  shell.Closed(true);
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(shell).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

} // namespace past_the_turn
