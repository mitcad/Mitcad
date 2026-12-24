// SPDX-License-Identifier: MIT
#pragma once

// A plate 40 x 55 x 16 with a U-shaped pocket, the tongue of material
// between its arms ending in a half circle of radius 2.5, the pocket's rim
// one closed tangent chain of 12 edges: for the tests of roundings wider
// than the rim's tightest bend (mitcad#6054, mitcad#6179).

#include <cmath>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test::tongue_pocket {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

inline constexpr double kTop = 16.0;
// A cubic Bézier quarter circle's handle, per unit of radius.
inline constexpr double kHandle = 0.55228474983079340;

enum class Ends { Free, Arcs };

struct Point {
  double x;
  double y;
};

inline TopoDS_Edge line(const Point& a, const Point& b, double z) {
  return BRepBuilderAPI_MakeEdge(gp_Pnt(a.x, a.y, z), gp_Pnt(b.x, b.y, z)).Edge();
}

// A quarter circle of radius r from a, leaving along `from`, to b, arriving
// along `to` (unit directions): a Bézier piece, or the arc itself.
inline TopoDS_Edge quarter(const Point& a, const Point& from, const Point& b, const Point& to, double r, double z,
                           Ends ends) {
  const gp_Pnt start(a.x, a.y, z);
  const gp_Pnt end(b.x, b.y, z);
  if (ends == Ends::Arcs) {
    const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(start, gp_Vec(from.x, from.y, 0.0), end).Value();
    return BRepBuilderAPI_MakeEdge(arc).Edge();
  }
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = start;
  poles(2) = gp_Pnt(a.x + kHandle * r * from.x, a.y + kHandle * r * from.y, z);
  poles(3) = gp_Pnt(b.x - kHandle * r * to.x, b.y - kHandle * r * to.y, z);
  poles(4) = end;
  const occ::handle<Geom_BezierCurve> curve = new Geom_BezierCurve(poles);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// The plate with its pocket `depth` deep, its faces named top and side_<n>.
inline ShapePtr plate(double depth, Ends ends) {
  const double z = kTop - depth;
  const Point up{0.0, 1.0};
  const Point down{0.0, -1.0};
  const Point left{-1.0, 0.0};
  const Point right{1.0, 0.0};
  BRepBuilderAPI_MakeWire wire;
  wire.Add(line({-8.5, 20.0}, {-8.5, 0.0}, z));
  wire.Add(quarter({-8.5, 0.0}, down, {0.0, -8.5}, right, 8.5, z, ends));
  wire.Add(quarter({0.0, -8.5}, right, {8.5, 0.0}, up, 8.5, z, ends));
  wire.Add(line({8.5, 0.0}, {8.5, 20.0}, z));
  wire.Add(quarter({8.5, 20.0}, up, {5.5, 23.0}, left, 3.0, z, ends));
  wire.Add(quarter({5.5, 23.0}, left, {2.5, 20.0}, down, 3.0, z, ends));
  wire.Add(line({2.5, 20.0}, {2.5, 0.0}, z));
  wire.Add(quarter({2.5, 0.0}, down, {0.0, -2.5}, left, 2.5, z, ends));
  wire.Add(quarter({0.0, -2.5}, left, {-2.5, 0.0}, up, 2.5, z, ends));
  wire.Add(line({-2.5, 0.0}, {-2.5, 20.0}, z));
  wire.Add(quarter({-2.5, 20.0}, up, {-5.5, 23.0}, left, 3.0, z, ends));
  wire.Add(quarter({-5.5, 23.0}, left, {-8.5, 20.0}, down, 3.0, z, ends));
  CHECK(wire.IsDone());
  const TopoDS_Shape pocket =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0.0, 0.0, kTop)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, 0.0), gp_Pnt(20.0, 35.0, kTop)).Shape();
  BRepAlgoAPI_Cut cut(block, pocket);
  cut.Build();
  CHECK(cut.IsDone());
  std::vector<Shape::NamedFace> faces;
  int count = 0;
  for (TopExp_Explorer f(cut.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    const bool top = surface.GetType() == GeomAbs_Plane &&
                     std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1.0e-9 &&
                     std::abs(surface.Plane().Location().Z() - kTop) < 1.0e-6;
    faces.push_back({face, {top ? std::string("top") : "side_" + std::to_string(++count)}});
  }
  return std::make_shared<Shape>(cut.Shape(), faces);
}

// The rim's straight edge at x = 8.5.
inline std::string right_rim(const Shape& body) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (curve.GetType() == GeomAbs_Line && middle.Distance(gp_Pnt(8.5, 10.0, kTop)) < 1.0e-6) {
      return body.edge_name(e);
    }
  }
  return std::string();
}

} // namespace test::tongue_pocket
