// SPDX-License-Identifier: MIT
#include "bridge/drawing.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <utility>
#include <vector>

#include "mitcad/geometry/drawing.hpp"
#include "mitcad_bridge/kernel/drawing.h"

namespace mitcad::bridge {
namespace {

gp_Pnt point(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }
gp_Dir direction(const std::array<double, 3>& d) { return gp_Dir(d[0], d[1], d[2]); }

void push_points(const std::vector<geometry::Point2>& points, rust::Vec<double>& out) {
  for (const geometry::Point2& p : points) {
    out.push_back(p[0]);
    out.push_back(p[1]);
  }
}

} // namespace

DrawingProjection project_view(const ShapeList& shapes, const DrawingView& view) {
  geometry::DrawingViewSpec spec;
  spec.toward_eye = direction(view.toward_eye);
  spec.x_axis = direction(view.x_axis);
  spec.hidden = view.hidden;
  spec.smooth = view.smooth;
  spec.exact = view.exact;
  spec.quick = view.quick;
  if (view.has_section) {
    spec.section = geometry::DrawingSection{point(view.section_origin), direction(view.section_normal)};
    // A section limited to its line (mitcad#2479).
    if (view.has_section_bound) {
      geometry::DrawingSectionBound bound;
      bound.along = direction(view.section_along);
      bound.from = view.section_from;
      bound.to = view.section_to;
      spec.section_bound = bound;
    }
    // A cross-section: only what lies in the plane (mitcad#3892).
    spec.cross_section = view.section_cross;
    // How far behind the cut it shows (mitcad#6983).
    if (view.section_depth > 0.0) {
      spec.section_depth = view.section_depth;
    }
    // A cutting line of more than one leg (mitcad#3954).
    if (view.path_kind == 1) {
      geometry::DrawingSectionPath path;
      path.kind = geometry::DrawingSectionPath::Kind::Offset;
      path.along = direction(view.path_along);
      for (std::size_t k = 0; k + 2 < view.path_legs.size(); k += 3) {
        geometry::DrawingSectionPath::Leg leg;
        leg.depth = view.path_legs[k];
        leg.from = view.path_legs[k + 1];
        leg.to = view.path_legs[k + 2];
        path.legs.push_back(leg);
      }
      spec.section_path = path;
    } else if (view.path_kind == 2) {
      geometry::DrawingSectionPath path;
      path.kind = geometry::DrawingSectionPath::Kind::Aligned;
      path.axis = direction(view.path_axis);
      // Each leg's start, direction, normal, from and to (mitcad#6983: any
      // number of them).
      constexpr std::size_t kLegValues = 11;
      for (std::size_t k = 0; k + kLegValues <= view.path_legs.size(); k += kLegValues) {
        const auto triple = [&](std::size_t at) {
          return std::array<double, 3>{view.path_legs[k + at], view.path_legs[k + at + 1], view.path_legs[k + at + 2]};
        };
        geometry::DrawingSectionPath::AlignedLeg leg;
        leg.start = point(triple(0));
        leg.along = direction(triple(3));
        leg.normal = direction(triple(6));
        leg.from = view.path_legs[k + 9];
        leg.to = view.path_legs[k + 10];
        path.aligned.push_back(leg);
      }
      spec.section_path = path;
    }
  }
  // The view's local sections (mitcad#3519).
  for (const DrawingLocalCut& local : view.local_cuts) {
    geometry::DrawingLocalCut cut;
    for (std::size_t k = 0; k + 1 < local.boundary.size(); k += 2) {
      cut.boundary.push_back({local.boundary[k], local.boundary[k + 1]});
    }
    cut.depth = local.depth;
    // Its plane set by a model reference (mitcad#3854).
    if (local.has_level) {
      cut.level = local.level;
    }
    // Its boundary's own sides (mitcad#3589): lines, arcs, Bézier curves.
    std::size_t at = 0;
    for (const std::uint8_t kind : local.side_kinds) {
      const std::size_t count = kind == 0 ? 4 : kind == 1 ? 5 : 8;
      if (at + count > local.side_values.size()) {
        break;
      }
      geometry::DrawingBoundarySide side;
      side.kind = kind == 0   ? geometry::DrawingBoundarySide::Kind::Line
                  : kind == 1 ? geometry::DrawingBoundarySide::Kind::Arc
                              : geometry::DrawingBoundarySide::Kind::Bezier;
      for (std::size_t k = 0; k < count; ++k) {
        side.values.push_back(local.side_values[at + k]);
      }
      at += count;
      cut.sides.push_back(std::move(side));
    }
    spec.local_cuts.push_back(std::move(cut));
  }
  // The shapes the section or the local sections leave whole
  // (mitcad#3135).
  if (view.has_section || !view.local_cuts.empty()) {
    for (const std::size_t i : view.uncut) {
      spec.uncut.push_back(i);
    }
  }
  spec.deflection = view.deflection;
  spec.quick_deviation = view.quick_deviation;
  spec.quick_chord_angle = view.quick_chord_angle;
  const geometry::DrawnView drawn = geometry::project_view(shapes.items(), spec);
  DrawingProjection out;
  out.polygonal = drawn.polygonal;
  for (const geometry::DrawnCurve& c : drawn.curves) {
    DrawingCurve curve;
    curve.visible = c.visible;
    curve.kind = static_cast<std::uint8_t>(c.kind == geometry::DrawnKind::Sharp    ? 0
                                           : c.kind == geometry::DrawnKind::Smooth ? 1
                                                                                   : 2);
    curve.shape = static_cast<std::uint8_t>(c.type == geometry::DrawnCurve::Type::Line       ? 0
                                            : c.type == geometry::DrawnCurve::Type::Arc      ? 1
                                            : c.type == geometry::DrawnCurve::Type::Polyline ? 2
                                                                                             : 3);
    push_points(c.points, curve.points);
    curve.center = {c.center[0], c.center[1]};
    curve.radius = c.radius;
    curve.start = c.start;
    curve.end = c.end;
    // A B-spline's own data (mitcad#853).
    curve.degree = static_cast<std::uint32_t>(c.degree);
    for (const double knot : c.knots) {
      curve.knots.push_back(knot);
    }
    push_points(c.poles, curve.poles);
    for (const double weight : c.weights) {
      curve.weights.push_back(weight);
    }
    // The shape it is an edge of (mitcad#1112).
    curve.source = static_cast<std::int32_t>(c.source);
    out.curves.push_back(std::move(curve));
  }
  for (std::size_t face = 0; face < drawn.cuts.size(); ++face) {
    for (const std::vector<geometry::Point2>& loop : drawn.cuts[face]) {
      DrawingLoop cut;
      cut.face = face;
      // The shape the face is of (mitcad#3135).
      cut.source = face < drawn.cut_sources.size() ? static_cast<std::int32_t>(drawn.cut_sources[face]) : -1;
      push_points(loop, cut.points);
      out.cuts.push_back(std::move(cut));
    }
  }
  return out;
}

rust::Vec<DrawingHole> round_holes(const geometry::Shape& shape) {
  rust::Vec<DrawingHole> out;
  for (const geometry::RoundHole& h : geometry::round_holes(shape)) {
    DrawingHole hole;
    hole.face = rust::String(h.face);
    hole.opening = {h.opening.X(), h.opening.Y(), h.opening.Z()};
    hole.direction = {h.direction.X(), h.direction.Y(), h.direction.Z()};
    hole.diameter = h.diameter;
    hole.through = h.through;
    hole.depth = h.depth;
    hole.cbore_diameter = h.cbore_diameter;
    hole.cbore_depth = h.cbore_depth;
    hole.csink_diameter = h.csink_diameter;
    hole.csink_angle = h.csink_angle;
    out.push_back(std::move(hole));
  }
  return out;
}

} // namespace mitcad::bridge
