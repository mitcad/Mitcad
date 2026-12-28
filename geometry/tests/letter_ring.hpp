// SPDX-License-Identifier: MIT
#pragma once

// The face of a raised letter "o" on a cylinder of a large radius
// (mitcad#7291): an oval ring, each of its two loops of two edges that meet
// at the top and at the bottom, seen from the front (along +y) round the
// origin. Of OCCT alone, for the port's tests (geometry.port.1804) and for
// test_exchange --write-letter (the UI tests' STEP file).

#include <array>
#include <cmath>
#include <initializer_list>
#include <stdexcept>

#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_XY.hxx>

namespace letter {

inline constexpr double kPi = 3.14159265358979323846;
// The reported letters' cylinder, its axis along z behind the origin.
inline constexpr double kRadius = 2142.661435908;
inline constexpr double kMiddle = 1.5 * kPi; // the origin's place round it (u)
// The edges' and vertices' tolerance: the parameter curves' ends may be
// this far apart.
inline constexpr double kTolerance = 1e-3;

// A loop round the origin: x to the right and z up, in millimetres. An oval,
// or two arcs that meet in points at the top and the bottom.
struct Loop {
  double halfWidth = 0.0;
  double halfHeight = 0.0;
  bool pointed = false;

  // Its side at x > 0 (`side` 1) or x < 0 (-1), from the top (t = 0) to the
  // bottom (t = pi).
  gp_XY at(double side, double t) const {
    if (pointed) {
      const double z = 1.0 - 2.0 * t / kPi;
      return gp_XY(side * halfWidth * (1.0 - z * z), halfHeight * z);
    }
    return gp_XY(side * halfWidth * std::sin(t), halfHeight * std::cos(t));
  }
  double area() const { return pointed ? 8.0 / 3.0 * halfWidth * halfHeight : kPi * halfWidth * halfHeight; }
};

// The reported letter's own loops, about.
inline Loop outer_loop() { return Loop{2.8, 3.84, false}; }
inline Loop opening() { return Loop{1.02, 2.3078, false}; }

// A point of the face (x, z) in the cylinder's parameters.
inline gp_Pnt2d parameters(const gp_XY& point) { return gp_Pnt2d(kMiddle + point.X() / kRadius, point.Y()); }

// The wire of a loop's two sides; the left side's parameter curve starts
// `top` and ends `bottom` away from the right side's ends (mm).
inline TopoDS_Wire wire_of(const occ::handle<Geom_CylindricalSurface>& surface, const Loop& loop, bool hole,
                           const gp_XY& top, const gp_XY& bottom) {
  BRep_Builder builder;
  std::array<TopoDS_Vertex, 2> ends;
  for (std::size_t i = 0; i < ends.size(); ++i) {
    const gp_Pnt2d uv = parameters(loop.at(1.0, i == 0 ? 0.0 : kPi));
    builder.MakeVertex(ends[i], surface->Value(uv.X(), uv.Y()), kTolerance);
  }
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (const double side : {1.0, -1.0}) {
    constexpr int kPoints = 25;
    const occ::handle<NCollection_HArray1<gp_Pnt2d>> points = new NCollection_HArray1<gp_Pnt2d>(1, kPoints);
    const occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, kPoints);
    for (int i = 1; i <= kPoints; ++i) {
      const double t = kPi * (i - 1) / (kPoints - 1);
      gp_XY point = loop.at(side, t);
      if (side < 0.0 && i == 1) {
        point += top;
      } else if (side < 0.0 && i == kPoints) {
        point += bottom;
      }
      points->SetValue(i, parameters(point));
      at->SetValue(i, t);
    }
    Geom2dAPI_Interpolate fit(points, at, false, 1.0e-12);
    fit.Perform();
    if (!fit.IsDone()) {
      throw std::runtime_error("letter ring: no curve through the side's points");
    }
    TopoDS_Edge edge;
    builder.MakeEdge(edge);
    builder.UpdateEdge(edge, fit.Curve(), surface, TopLoc_Location(), kTolerance);
    builder.Range(edge, 0.0, kPi);
    builder.Add(edge, ends[0].Oriented(TopAbs_FORWARD));
    builder.Add(edge, ends[1].Oriented(TopAbs_REVERSED));
    if (!BRepLib::BuildCurve3d(edge, 1e-5)) {
      throw std::runtime_error("letter ring: no curve in space for a side");
    }
    // Down the right side is clockwise in the parameters: a hole's way round.
    const bool forward = (side > 0.0) == hole;
    builder.Add(wire, edge.Oriented(forward ? TopAbs_FORWARD : TopAbs_REVERSED));
  }
  wire.Closed(true);
  return wire;
}

// The letter's face with the opening `hole`, whose sides' parameter curves
// are `top` and `bottom` (mm) apart at its ends.
inline TopoDS_Face face_of(const Loop& hole, const gp_XY& top, const gp_XY& bottom) {
  const occ::handle<Geom_CylindricalSurface> surface =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0.0, kRadius, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), kRadius);
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, surface, Precision::Confusion());
  builder.Add(face, wire_of(surface, outer_loop(), false, gp_XY(0.0, 0.0), gp_XY(0.0, 0.0)));
  builder.Add(face, wire_of(surface, hole, true, top, bottom));
  return face;
}

} // namespace letter
