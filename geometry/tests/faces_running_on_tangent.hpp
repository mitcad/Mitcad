// SPDX-License-Identifier: MIT
#pragma once

// Bodies whose two faces meet along an edge at an angle that falls below a
// tenth of a radian, which the kernel's fillet takes for tangent: the edge is
// split at a vertex V there, so that a rounding of its sharp part stops at V
// though the same two faces run on past it (mitcad#6382).

#include <cmath>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GeomFill.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

namespace run_on {

struct Body {
  TopoDS_Shape        shape;   // the edge split at `ends`
  std::vector<gp_Pnt> ends;    // where the rounded edge ends though its faces run on
  gp_Pnt              middle;  // on the rounded edge, on no other
  double              section; // the integral of tan(a/2) - a/2 along it, a the faces' angle
  int                 pieces;  // the edges the rounded part has, a face of the kernel's rounding along each
};

// The integral of f over a..b by the midpoint rule.
template <typename F>
double integral(const F& f, double a, double b) {
  constexpr int kSteps = 2000;
  const double  h      = (b - a) / kSteps;
  double        sum    = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    sum += f(a + (i + 0.5) * h);
  }
  return sum * h;
}

// A rounding of radius 1 between two flat faces turned by the angle a adds
// or takes this area of its section.
inline double section_area(double a) {
  return std::tan(0.5 * a) - 0.5 * a;
}

// A copy of the body with its edge through the points split there; null
// where that fails.
inline TopoDS_Shape split_at(const TopoDS_Shape& body, const std::vector<gp_Pnt>& points) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  for (const gp_Pnt& p : points) {
    tools.Append(BRepBuilderAPI_MakeVertex(p).Vertex());
  }
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.Build();
  if (!splitter.IsDone() || splitter.HasErrors()) {
    return TopoDS_Shape();
  }
  const TopExp_Explorer solid(splitter.Shape(), TopAbs_SOLID);
  return solid.More() ? BRepBuilderAPI_Copy(solid.Current()).Shape() : TopoDS_Shape();
}

// The vertex at a point; null where there is none.
inline TopoDS_Vertex vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1.0e-5) {
      return TopoDS::Vertex(v.Current());
    }
  }
  return TopoDS_Vertex();
}

// How many faces meet at the vertex at a point; 0 where there is none.
inline int faces_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    count += vertex_at(f.Current(), p).IsNull() ? 0 : 1;
  }
  return count;
}

// The edge through a point; null where there is none.
inline TopoDS_Edge edge_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  const TopoDS_Vertex                                           at = BRepBuilderAPI_MakeVertex(p).Vertex();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(at, edges(i));
    if (distance.IsDone() && distance.Value() < 1.0e-4) {
      return TopoDS::Edge(edges(i));
    }
  }
  return TopoDS_Edge();
}

inline occ::handle<Geom_Curve> parabola(const gp_Pnt& first, const gp_Pnt& middle, const gp_Pnt& last) {
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = first;
  poles(2) = middle;
  poles(3) = last;
  return occ::handle<Geom_Curve>(new Geom_BezierCurve(poles));
}

constexpr double kLength = 6.0; // the flat body's common edge along x

inline gp_Pnt on_parabola(double x) {
  return gp_Pnt(x, x * x / 24.0, 0.0);
}

// A flat top (z = 0) beside a ruled one rising (concave) or falling (convex)
// from their common edge y = x^2 / 24, x = 0 to 6, at the slope
// 0.02 + 0.02 (6 - x)^2 along y, walls 8 deep under both. The edge is split
// at x = end; the part from 0 to there is the one to round.
inline Body flat_and_ruled(bool concave, double end) {
  constexpr double kWidth = 4.0, kDepth = 8.0;
  const double     side  = concave ? 1.0 : -1.0;
  const auto       slope = [](double x) { return 0.02 + 0.02 * (kLength - x) * (kLength - x); };
  // Each curve is a parabola over x = 0 to 6, its middle pole on the
  // tangents at its ends.
  const gp_Pnt                  last = on_parabola(kLength);
  const gp_Pnt                  start(0.0, 0.0, 0.0), corner(kLength, -4.0, 0.0), corner_in(0.0, -4.0, 0.0);
  const occ::handle<Geom_Curve> inner = parabola(start, gp_Pnt(0.5 * kLength, 0.0, 0.0), last);
  const occ::handle<Geom_Curve> outer = parabola(gp_Pnt(0.0, kWidth, side * kWidth * slope(0.0)),
                                                 gp_Pnt(0.5 * kLength, kWidth, side * kWidth * slope(kLength)),
                                                 gp_Pnt(kLength, last.Y() + kWidth, side * kWidth * slope(kLength)));
  BRepBuilderAPI_MakeWire       wire;
  wire.Add(BRepBuilderAPI_MakeEdge(inner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(last, corner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(corner, corner_in).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(corner_in, start).Edge());
  const TopoDS_Face               flat = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const occ::handle<Geom_Surface> surface = GeomFill::Surface(inner, outer);
  const TopoDS_Face               ruled   = BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
  const gp_Vec                    down(0.0, 0.0, -kDepth);
  const TopoDS_Shape              body =
    BRepAlgoAPI_Fuse(BRepPrimAPI_MakePrism(flat, down).Shape(), BRepPrimAPI_MakePrism(ruled, down).Shape()).Shape();
  const auto area = [&slope](double x) {
    const double along = std::sqrt(1.0 + x * x / 144.0); // the edge's length per x
    return section_area(std::atan(slope(x) * along)) * along;
  };
  return {split_at(body, {on_parabola(end)}), {on_parabola(end)}, on_parabola(0.4 * kLength),
          integral(area, 0.0, end), 1};
}

// A ball of radius 10 at the origin and a cylinder about z at x = 5 through
// it, joined (concave) or their common body (convex): they cross in two
// curves, over and under z = 0, that come within 2 * low of each other at the
// waist, where the surfaces meet at the angle asin(low / 10). The upper
// curve is split `half` to each side of the waist; the long way round is the
// part to round.
inline Body ball_and_cylinder(bool concave, double low, double half) {
  const double       pi       = std::acos(-1.0);
  const double       radius   = std::sqrt(100.0 - low * low) - 5.0;
  const auto         on_curve = [radius](double angle) {
    const double x = 5.0 + radius * std::cos(angle), y = radius * std::sin(angle);
    return gp_Pnt(x, y, std::sqrt(100.0 - x * x - y * y));
  };
  // Both surfaces' seams meet the crossing curves opposite the waist, which
  // splits the part to round in two.
  const TopoDS_Shape ball =
    BRepPrimAPI_MakeSphere(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(-1.0, 0.0, 0.0)), 10.0).Shape();
  const TopoDS_Shape cylinder =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(5.0, 0.0, -15.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)), radius,
                             30.0)
      .Shape();
  const TopoDS_Shape body =
    concave ? BRepAlgoAPI_Fuse(ball, cylinder).Shape() : BRepAlgoAPI_Common(ball, cylinder).Shape();
  const double       at   = half / radius;
  const auto         area = [&on_curve](double angle) {
    const gp_Vec normal(gp_Pnt(0.0, 0.0, 0.0), on_curve(angle));
    const double step = 1.0e-5;
    return section_area(normal.Angle(gp_Vec(std::cos(angle), std::sin(angle), 0.0)))
           * on_curve(angle - step).Distance(on_curve(angle + step)) / (2.0 * step);
  };
  return {split_at(body, {on_curve(at), on_curve(-at)}), {on_curve(at), on_curve(-at)}, on_curve(0.75 * pi),
          integral(area, at, 2.0 * pi - at), 2};
}

} // namespace run_on
