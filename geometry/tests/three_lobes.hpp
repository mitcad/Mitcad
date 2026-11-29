// SPDX-License-Identifier: MIT
#pragma once

// A three-lobed body (mitcad#2699, GitHub mitcad/Mitcad#803), as the
// reported design builds it: a rod of radius 11, 35.5 long along z from
// z = 0, its axis 9.352797 from the z axis on +x, its rim at z = 0 rounded
// with 11 (a dome: the hemisphere about (9.352797, 0, 11)), and two copies
// turned 120 and 240 degrees about the z axis joined to it. The copies
// overlap (their axes 16.2 apart): between two lobes runs a straight valley
// 12.119 from the z axis (z 11 to 35.5) and on from it, between their
// domes, an arc in the plane between them down to the point on the z axis
// where the three domes meet (z = 11 - sqrt(121 - 9.352797^2) = 5.210).
// Lobe k's valleys with lobe k + 1 lie in the plane at 60 + 120 k degrees.
// The flat end is at z = 35.5. Helpers of the tests that round and shell
// it.

#include <cmath>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test::three_lobes {

using namespace mitcad::geometry;

inline constexpr double kCentre = 9.352796851333972; // the lobe's axis from the z axis
inline constexpr double kRadius = 11.0;
inline constexpr double kLength = 35.5;

inline double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

inline double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return std::abs(props.Mass());
}

// One valid solid whose shells are closed.
inline bool closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

inline bool holds_face_starting(const Shape& shape, const std::string& start) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, start.size(), start) == 0) {
        return true;
      }
    }
  }
  return false;
}

// The rod (Extrude1, F2) with its rim at z = 0 rounded with 11 (Fillet1,
// F3); null where either fails.
inline ShapePtr domed_rod() {
  Segment circle;
  circle.name = "c1";
  circle.kind = SegmentKind::Circle;
  circle.center = gp_Pnt2d(kCentre, 0.0);
  circle.radius = kRadius;
  Loop loop;
  loop.segments.push_back(circle);
  Region region;
  region.name = "r{c1}";
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = kLength;
  const ShapePtr rod = extrude(spec);
  for (int e = 0; e < rod->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(rod->edge(e));
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(a.Z()) < 1e-9 && std::abs(b.Z()) < 1e-9) {
      return fillet("F3", *rod, std::vector<std::string>{rod->edge_name(e)}, kRadius);
    }
  }
  return nullptr;
}

// `shape` turned `degrees` about the z axis, its names as the pattern's
// copy `rename` ("F4:inst1") gives them.
inline ShapePtr turned(const Shape& shape, double degrees, const std::string& rename) {
  const double a = degrees * 3.14159265358979323846 / 180.0;
  Affine map;
  map.linear = {{{std::cos(a), -std::sin(a), 0.0}, {std::sin(a), std::cos(a), 0.0}, {0.0, 0.0, 1.0}}};
  return transform_shape(shape, map, rename);
}

// `a` and `b` joined; null where that is not one piece.
inline ShapePtr joined(const Shape& a, const Shape& b) {
  const BooleanResult result = boolean(BooleanOp::Join, {&a}, b);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The lobes: the rod and its copies (CircularPattern1, F4).
struct Lobes {
  ShapePtr lobe[3];
  ShapePtr body; // all three joined
  ShapePtr two;  // lobes 0 and 1 joined
};

inline Lobes lobes() {
  Lobes out;
  out.lobe[0] = domed_rod();
  if (!out.lobe[0]) {
    return out;
  }
  out.lobe[1] = turned(*out.lobe[0], 120.0, "F4:inst1");
  out.lobe[2] = turned(*out.lobe[0], 240.0, "F4:inst2");
  out.two = joined(*out.lobe[0], *out.lobe[1]);
  if (out.two) {
    out.body = joined(*out.two, *out.lobe[2]);
  }
  return out;
}

// The middle of an edge.
inline gp_Pnt middle(const TopoDS_Shape& edge) {
  const BRepAdaptor_Curve curve(TopoDS::Edge(edge));
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The name of the straight valley in the plane at `degrees` (12.119 from
// the z axis); empty where there is none.
inline std::string valley_line(const Shape& body, double degrees) {
  const double a = degrees * 3.14159265358979323846 / 180.0;
  const double from_axis = kCentre * std::cos(3.14159265358979323846 / 3.0) +
                           std::sqrt(kRadius * kRadius - std::pow(kCentre * std::sin(3.14159265358979323846 / 3.0), 2));
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRepAdaptor_Curve(TopoDS::Edge(body.edge(e))).GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt m = middle(body.edge(e));
    if (std::abs(m.X() - from_axis * std::cos(a)) < 1e-6 && std::abs(m.Y() - from_axis * std::sin(a)) < 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The name of the valley's arc between two domes in the plane at
// `degrees` (below the domes' rims at z = 11, on that side of the z axis);
// empty where there is none.
inline std::string valley_arc(const Shape& body, double degrees) {
  const double a = degrees * 3.14159265358979323846 / 180.0;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge) || BRepAdaptor_Curve(edge).GetType() == GeomAbs_Line) {
      continue;
    }
    const gp_Pnt m = middle(edge);
    const double across = -std::sin(a) * m.X() + std::cos(a) * m.Y();
    const double along = std::cos(a) * m.X() + std::sin(a) * m.Y();
    if (std::abs(across) < 1e-6 && along > 0.1 && m.Z() > 1e-6 && m.Z() < kRadius - 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The names of the faces in the plane of the flat end (z = 35.5).
inline std::vector<std::string> flat_end(const Shape& body) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    if (BRepAdaptor_Surface(body.face(f)).GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(f), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - kLength) < 1e-6 && std::abs(z1 - kLength) < 1e-6) {
      names.push_back(body.face_names(f).front());
    }
  }
  return names;
}

} // namespace test::three_lobes
