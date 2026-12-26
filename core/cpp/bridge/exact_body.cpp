// SPDX-License-Identifier: MIT
#include "bridge/exact_body.hpp"

#include <cstddef>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "mitcad/geometry/exact_body.hpp"
#include "mitcad_bridge/kernel/exact_body.h"

namespace mitcad::bridge {
namespace {

// The numbers of a curve or surface, read in the order the Rust half writes
// them.
class Numbers {
public:
  explicit Numbers(const rust::Vec<double>& values) : m_values(values) {}

  std::size_t left() const { return m_values.size() - m_at; }
  double next() {
    if (m_at >= m_values.size()) throw std::invalid_argument("exact body: a curve or surface is not complete");
    return m_values[m_at++];
  }
  gp_Pnt point() {
    const double x = next(), y = next(), z = next();
    return {x, y, z};
  }
  gp_Vec vector() { return gp_Vec(point().XYZ()); }
  gp_Dir direction() { return gp_Dir(vector()); }
  gp_Pnt2d point2() {
    const double x = next(), y = next();
    return {x, y};
  }

private:
  const rust::Vec<double>& m_values;
  std::size_t m_at = 0;
};

geometry::ExactEdge edge_of(const ExactEdgeData& data) {
  geometry::ExactEdge edge;
  edge.first = data.first;
  edge.last = data.last;
  edge.vertices = {static_cast<int>(data.from), static_cast<int>(data.to)};
  Numbers in(data.numbers);
  geometry::ExactCurve& curve = edge.curve;
  if (data.kind == 2) {
    curve.kind = geometry::ExactCurveKind::Cubic;
    while (in.left() > 0) {
      curve.params.push_back(in.next());
      curve.points.push_back(in.point());
      curve.tangents.push_back(in.vector());
    }
    return edge;
  }
  curve.kind = data.kind == 1 ? geometry::ExactCurveKind::Circle : geometry::ExactCurveKind::Line;
  curve.origin = in.point();
  curve.direction = in.direction();
  if (data.kind == 1) {
    curve.x_axis = in.direction();
    curve.radius = in.next();
  }
  return edge;
}

geometry::ExactUse use_of(const ExactUseData& data) {
  geometry::ExactUse use;
  use.edge = static_cast<int>(data.edge);
  use.reversed = data.reversed;
  Numbers in(data.numbers);
  while (in.left() > 0) {
    use.params.push_back(in.next());
    use.points.push_back(in.point2());
    if (data.kind == 1) use.tangents.emplace_back(in.point2().XY());
  }
  return use;
}

geometry::ExactFace face_of(const ExactFaceData& data) {
  geometry::ExactFace face;
  face.name = std::string(data.name);
  face.reversed = data.reversed;
  geometry::ExactSurface& surface = face.surface;
  Numbers in(data.numbers);
  if (data.kind == 3) {
    surface.kind = geometry::ExactSurfaceKind::Ruled;
    surface.first = in.next();
    surface.last = in.next();
    while (in.left() > 0) {
      surface.params.push_back(in.next());
      for (std::size_t rail = 0; rail < 2; ++rail) {
        surface.points[rail].push_back(in.point());
        surface.tangents[rail].push_back(in.vector());
      }
    }
  } else {
    surface.kind = data.kind == 0   ? geometry::ExactSurfaceKind::Plane
                   : data.kind == 1 ? geometry::ExactSurfaceKind::Cylinder
                                    : geometry::ExactSurfaceKind::Cone;
    surface.origin = in.point();
    surface.axis = in.direction();
    surface.x_axis = in.direction();
    if (data.kind != 0) surface.radius = in.next();
    if (data.kind == 2) surface.half_angle = in.next();
  }
  for (const ExactUseData& use : data.uses) {
    if (use.boundary > face.loops.size()) throw std::invalid_argument("exact body: a face's loops are out of order");
    if (use.boundary == face.loops.size()) face.loops.emplace_back();
    face.loops[use.boundary].push_back(use_of(use));
  }
  return face;
}

} // namespace

std::shared_ptr<geometry::Shape> exact_body(rust::Slice<const double> vertices,
                                            rust::Slice<const ExactEdgeData> edges,
                                            rust::Slice<const ExactFaceData> faces, double tolerance) {
  geometry::ExactBodySpec spec;
  spec.tolerance = tolerance;
  if (vertices.size() % 3 != 0) throw std::invalid_argument("exact body: the vertices are not complete");
  for (std::size_t i = 0; i < vertices.size(); i += 3) {
    spec.vertices.emplace_back(vertices[i], vertices[i + 1], vertices[i + 2]);
  }
  for (const ExactEdgeData& edge : edges) spec.edges.push_back(edge_of(edge));
  for (const ExactFaceData& face : faces) spec.faces.push_back(face_of(face));
  return geometry::exact_body(spec);
}

} // namespace mitcad::bridge
