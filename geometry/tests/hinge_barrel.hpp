// SPDX-License-Identifier: MIT
#pragma once

// A hinge leaf with its barrel, rebuilt from the picture of GitHub
// mitcad/Mitcad#1319 (mitcad#3796), for the test and the probe of its end
// rim's rounding (test_fillet_hinge_rim.cpp, probe_fillet_hinge_rim.cpp).
//
// The bodies (mm): one extrusion along y (0 to 40) of a section in (x, z):
// a leaf 2.5 thick (x -25 to the barrel, z 0 to 2.5) and a barrel of radius
// 3.5 about (0, 3) whose bottom is cut flat at z 0 (the leaf's bottom) and
// bevelled at 45 degrees on its far side up to the circle at -20 degrees; a
// knuckle notch cut from the front (y -1 to 5, x from `notch` on) leaves the
// barrel's end face at y 5 with the leaf going on in front of it; and
// optionally a countersunk hole about the barrel's axis in the end face
// (1.8 at the face, a cone down to 0.6 at 1.2 deep, the hole 10 deep).
// - Blend: the leaf's top meets the barrel through a concave arc of 1
//   tangent to both (in the section), so the rim (the end face's edge with
//   the cylinder) runs on tangentially into the arc's edge.
// - Valley: the leaf's top ends at x -4.5 in a sharp edge; a wall goes down
//   to a floor at z 1.2 that meets the barrel through a concave arc of 0.6.

#include <cmath>
#include <functional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/revolve.hpp"

namespace hinge_barrel {

using mitcad::geometry::BooleanOp;
using mitcad::geometry::BooleanResult;
using mitcad::geometry::ExtrudeSpec;
using mitcad::geometry::Frame;
using mitcad::geometry::Loop;
using mitcad::geometry::Region;
using mitcad::geometry::RevolveSpec;
using mitcad::geometry::Segment;
using mitcad::geometry::SegmentKind;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 3.5;    // the barrel's
constexpr double kAxisZ = 3.0;     // its axis at x 0, z 3, along y
constexpr double kLeaf = 2.5;      // the leaf's thickness
constexpr double kLeafEnd = -25.0; // the leaf's free side
constexpr double kBevelAt = -20.0 * kPi / 180.0;
constexpr double kEnd = 5.0;     // the barrel's end face, y
constexpr double kLength = 40.0; // the extrusion's
constexpr double kWall = -4.5;   // the valley's wall, x
constexpr double kFloor = 1.2;   // the valley's floor, z

enum class Kind { Blend, Valley };

inline Segment line(const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

// The arc about `centre` counter-clockwise from `from` to `to` (radians).
inline Segment arc(const gp_Pnt2d& centre, double radius, double from, double to) {
  Segment s;
  s.kind = SegmentKind::Arc;
  s.center = centre;
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// The segments named c1, c2, ... in a ring.
inline Region ring(const std::vector<Segment>& segments) {
  const int n = static_cast<int>(segments.size());
  const auto key = [n](int i) { return "c" + std::to_string(((i % n) + n) % n + 1); };
  Region region;
  Loop loop;
  region.name = "r{";
  for (int i = 0; i < n; ++i) {
    Segment s = segments[static_cast<std::size_t>(i)];
    s.name = key(i) + "[" + key(i - 1) + "," + key(i + 1) + "]";
    region.name += (i == 0 ? "" : ",") + s.name;
    loop.segments.push_back(s);
  }
  region.name += "}";
  region.loops.push_back(loop);
  return region;
}

inline double angle(const gp_Pnt2d& from, const gp_Pnt2d& to) {
  return std::atan2(to.Y() - from.Y(), to.X() - from.X());
}

// The section in (x, z), counter-clockwise from the leaf's bottom.
inline Region section(Kind kind) {
  const gp_Pnt2d axis(0.0, kAxisZ);
  const gp_Pnt2d bevel_top(kRadius * std::cos(kBevelAt), kAxisZ + kRadius * std::sin(kBevelAt));
  const gp_Pnt2d bevel_foot(bevel_top.X() - bevel_top.Y(), 0.0);
  const gp_Pnt2d leaf_bottom(kLeafEnd, 0.0);
  const gp_Pnt2d leaf_top(kLeafEnd, kLeaf);
  // The concave arc between the line z = `level` (material below) and the
  // barrel (outside it), of radius `r`, on the leaf's side.
  const auto blend = [&axis](double level, double r, gp_Pnt2d& centre, gp_Pnt2d& on_line, gp_Pnt2d& on_barrel) {
    const double dz = level + r - kAxisZ;
    const double x = -std::sqrt((kRadius + r) * (kRadius + r) - dz * dz);
    centre = gp_Pnt2d(x, level + r);
    on_line = gp_Pnt2d(x, level);
    const double k = kRadius / (kRadius + r);
    on_barrel = gp_Pnt2d(axis.X() + k * (centre.X() - axis.X()), axis.Y() + k * (centre.Y() - axis.Y()));
  };
  std::vector<Segment> segments;
  segments.push_back(line(leaf_bottom, bevel_foot));
  segments.push_back(line(bevel_foot, bevel_top));
  gp_Pnt2d centre;
  gp_Pnt2d on_line;
  gp_Pnt2d on_barrel;
  if (kind == Kind::Blend) {
    blend(kLeaf, 1.0, centre, on_line, on_barrel);
    segments.push_back(arc(axis, kRadius, kBevelAt, angle(axis, on_barrel)));
    segments.push_back(arc(centre, 1.0, -0.5 * kPi, angle(centre, on_barrel)));
    segments.push_back(line(on_line, leaf_top));
  } else {
    blend(kFloor, 0.6, centre, on_line, on_barrel);
    // (Past the circle's leftmost point: below the axis.)
    segments.push_back(arc(axis, kRadius, kBevelAt, angle(axis, on_barrel) + 2.0 * kPi));
    segments.push_back(arc(centre, 0.6, -0.5 * kPi, angle(centre, on_barrel)));
    segments.push_back(line(on_line, gp_Pnt2d(kWall, kFloor)));
    segments.push_back(line(gp_Pnt2d(kWall, kFloor), gp_Pnt2d(kWall, kLeaf)));
    segments.push_back(line(gp_Pnt2d(kWall, kLeaf), leaf_top));
  }
  segments.push_back(line(leaf_top, leaf_bottom));
  return ring(segments);
}

// A section in (x, z) at y `at`, extruded towards -y by `length`.
inline ShapePtr extruded(const std::string& feature, double at, Region region, double length) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0.0, at, 0.0);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.direction = spec.frame.normal();
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = length;
  return mitcad::geometry::extrude(spec);
}

inline ShapePtr cut(const Shape& body, const Shape& tool) {
  const BooleanResult result = mitcad::geometry::boolean(BooleanOp::Cut, {&body}, tool);
  if (result.pieces.size() != 1) {
    throw std::runtime_error("the cut gave " + std::to_string(result.pieces.size()) + " pieces");
  }
  return result.pieces.front().shape;
}

// F1 the extrusion, F2 the notch, F3 the countersunk hole.
inline ShapePtr hinge(Kind kind, double notch, bool countersink) {
  ShapePtr body = extruded("F1", kLength, section(kind), kLength);
  const Region box = ring({line(gp_Pnt2d(notch, -1.0), gp_Pnt2d(10.0, -1.0)),
                           line(gp_Pnt2d(10.0, -1.0), gp_Pnt2d(10.0, 10.0)),
                           line(gp_Pnt2d(10.0, 10.0), gp_Pnt2d(notch, 10.0)),
                           line(gp_Pnt2d(notch, 10.0), gp_Pnt2d(notch, -1.0))});
  body = cut(*body, *extruded("F2", kEnd, box, kEnd + 1.0));
  if (countersink) {
    // In the plane z = 3 through the axis: x along x, y along y.
    RevolveSpec spec;
    spec.feature = "F3";
    spec.frame.origin = gp_Pnt(0.0, kEnd, kAxisZ);
    spec.frame.x_axis = gp_Dir(1, 0, 0);
    spec.frame.y_axis = gp_Dir(0, 1, 0);
    spec.regions = {ring({line(gp_Pnt2d(0.0, -0.2), gp_Pnt2d(1.8, -0.2)), line(gp_Pnt2d(1.8, -0.2), gp_Pnt2d(1.8, 0.0)),
                          line(gp_Pnt2d(1.8, 0.0), gp_Pnt2d(0.6, 1.2)), line(gp_Pnt2d(0.6, 1.2), gp_Pnt2d(0.6, 10.0)),
                          line(gp_Pnt2d(0.6, 10.0), gp_Pnt2d(0.0, 10.0)),
                          line(gp_Pnt2d(0.0, 10.0), gp_Pnt2d(0.0, -0.2))})};
    spec.axis = gp_Ax1(gp_Pnt(0.0, kEnd, kAxisZ), gp_Dir(0, 1, 0));
    spec.angle1 = 2.0 * kPi;
    body = cut(*body, *mitcad::geometry::revolve(spec));
  }
  return body;
}

inline gp_Pnt middle(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

inline std::vector<int> edges_where(const Shape& body, const std::function<bool(const gp_Pnt&)>& pick) {
  std::vector<int> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (!BRep_Tool::Degenerated(body.edge(e)) && pick(middle(body.edge(e)))) {
      found.push_back(e);
    }
  }
  return found;
}

inline double from_axis(const gp_Pnt& p) { return std::hypot(p.X(), p.Z() - kAxisZ); }

// The rim: on the end face, on the barrel's circle, its middle above the
// axis.
inline std::vector<int> rim_of(const Shape& body) {
  return edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kEnd) < 1e-6 && std::abs(from_axis(p) - kRadius) < 1e-6 && p.Z() > kAxisZ + 1.0;
  });
}

// The edges of the picture's small roundings beside the rim's start: the
// end face's other edges on the leaf's side of the barrel (x below -1), the
// notch's top edge (on the leaf's top at x `notch`) and the valley wall's.
inline std::vector<int> small_edges(const Shape& body, Kind kind, double notch) {
  return edges_where(body, [kind, notch](const gp_Pnt& p) {
    // (Not the countersink's edges, within 1.8 of the axis.)
    const bool on_end = std::abs(p.Y() - kEnd) < 1e-6 && p.X() < -1.0 && from_axis(p) > 2.0 &&
                        std::abs(from_axis(p) - kRadius) > 1e-6;
    const bool notch_top = std::abs(p.X() - notch) < 1e-6 && std::abs(p.Z() - kLeaf) < 1e-6;
    const bool wall_top = kind == Kind::Valley && std::abs(p.X() - kWall) < 1e-6 && std::abs(p.Z() - kLeaf) < 1e-6;
    return on_end || notch_top || wall_top;
  });
}

} // namespace hinge_barrel
