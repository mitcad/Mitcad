// SPDX-License-Identifier: MIT
#include "bridge/sketch_ref.hpp"

#include <array>
#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/sketch_ref.hpp"
// Curves of free edges (mitcad#2395).
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad_bridge/kernel/sketch_ref.h"

namespace mitcad::bridge {
namespace {

std::array<double, 3> xyz(const gp_Pnt& p) { return {p.X(), p.Y(), p.Z()}; }

std::array<double, 3> xyz(const gp_Dir& d) { return {d.X(), d.Y(), d.Z()}; }

ModelCurve convert(const geometry::ModelCurve& c) {
  ModelCurve out{};
  switch (c.kind) {
  case geometry::ModelCurveKind::Point:
    out.kind = ModelCurveKind::Point;
    break;
  case geometry::ModelCurveKind::Line:
    out.kind = ModelCurveKind::Line;
    break;
  case geometry::ModelCurveKind::Conic:
    out.kind = ModelCurveKind::Conic;
    break;
  case geometry::ModelCurveKind::BSpline:
    out.kind = ModelCurveKind::BSpline;
    break;
  case geometry::ModelCurveKind::Helix:
    // (Helices are paths only, mitcad#385: a shape's edges come as
    // B-splines.)
    throw std::invalid_argument("a helix is not an edge's curve");
  }
  out.start = xyz(c.start);
  out.end = xyz(c.end);
  out.center = xyz(c.center);
  out.normal = xyz(c.normal);
  out.x_axis = xyz(c.x_axis);
  out.major = c.major;
  out.minor = c.minor;
  out.first = c.first;
  out.last = c.last;
  out.closed = c.closed;
  out.degree = static_cast<std::uint32_t>(c.degree);
  for (const gp_Pnt& p : c.poles) {
    out.poles.push_back(p.X());
    out.poles.push_back(p.Y());
    out.poles.push_back(p.Z());
  }
  for (const double w : c.weights) {
    out.weights.push_back(w);
  }
  for (const double k : c.knots) {
    out.knots.push_back(k);
  }
  return out;
}

gp_Pnt point(const std::array<double, 3>& p) { return {p[0], p[1], p[2]}; }

gp_Dir direction(const std::array<double, 3>& d) { return {d[0], d[1], d[2]}; }

// The inverse of convert.
geometry::ModelCurve curve_of(const ModelCurve& c) {
  geometry::ModelCurve out;
  switch (c.kind) {
  case ModelCurveKind::Point:
    out.kind = geometry::ModelCurveKind::Point;
    out.start = point(c.start);
    return out;
  case ModelCurveKind::Line:
    out.kind = geometry::ModelCurveKind::Line;
    out.start = point(c.start);
    out.end = point(c.end);
    return out;
  case ModelCurveKind::Conic:
    out.kind = geometry::ModelCurveKind::Conic;
    out.center = point(c.center);
    out.normal = direction(c.normal);
    out.x_axis = direction(c.x_axis);
    out.major = c.major;
    out.minor = c.minor;
    out.first = c.first;
    out.last = c.last;
    out.closed = c.closed;
    return out;
  case ModelCurveKind::BSpline:
    out.kind = geometry::ModelCurveKind::BSpline;
    out.degree = static_cast<int>(c.degree);
    for (std::size_t i = 0; i + 2 < c.poles.size(); i += 3) {
      out.poles.emplace_back(c.poles[i], c.poles[i + 1], c.poles[i + 2]);
    }
    out.weights.assign(c.weights.begin(), c.weights.end());
    out.knots.assign(c.knots.begin(), c.knots.end());
    return out;
  }
  throw std::invalid_argument("a curve of an unknown kind");
}

} // namespace

rust::Vec<ModelCurve> model_curves(const geometry::Shape& shape, rust::Str name) {
  rust::Vec<ModelCurve> result;
  for (const geometry::ModelCurve& c : geometry::curves_of(shape, std::string(name))) {
    result.push_back(convert(c));
  }
  return result;
}

rust::Vec<NamedBoundaryCurve> face_boundary(const geometry::Shape& shape, rust::Str face) {
  rust::Vec<NamedBoundaryCurve> result;
  for (const geometry::NamedBoundaryCurve& c : geometry::face_boundary(shape, std::string(face))) {
    NamedBoundaryCurve edge{};
    edge.name = rust::String(c.name);
    edge.curve = convert(c.curve);
    result.push_back(std::move(edge));
  }
  return result;
}

IndexedElement indexed_element(const geometry::Shape& shape, std::uint8_t kind, std::size_t index) {
  const geometry::IndexedElement element =
      geometry::indexed_element(shape, static_cast<char>(kind), static_cast<int>(index));
  IndexedElement out{};
  out.found = element.found;
  out.name = rust::String(element.name);
  for (const geometry::ModelCurve& c : element.curves) {
    out.curves.push_back(convert(c));
  }
  return out;
}

rust::Vec<NamedBoundaryCurve> named_edge_curves(const geometry::Shape& shape) {
  rust::Vec<NamedBoundaryCurve> result;
  for (const geometry::NamedBoundaryCurve& c : geometry::named_edge_curves(shape)) {
    NamedBoundaryCurve edge{};
    edge.name = rust::String(c.name);
    edge.curve = convert(c.curve);
    result.push_back(std::move(edge));
  }
  return result;
}

rust::Vec<SectionPiece> section_curves(const geometry::Shape& shape, rust::Str name, std::array<double, 3> origin,
                                       std::array<double, 3> normal) {
  rust::Vec<SectionPiece> result;
  for (const geometry::SectionCurve& c :
       geometry::section_curves(shape, std::string(name), gp_Pnt(origin[0], origin[1], origin[2]),
                                gp_Dir(normal[0], normal[1], normal[2]))) {
    SectionPiece piece{};
    piece.curve = convert(c.curve);
    for (const std::string& face : c.faces) {
      piece.faces.push_back(rust::String(face));
    }
    result.push_back(std::move(piece));
  }
  return result;
}

rust::Vec<double> section_points(const geometry::Shape& shape, rust::Str name, std::array<double, 3> origin,
                                 std::array<double, 3> normal) {
  rust::Vec<double> result;
  for (const gp_Pnt& p :
       geometry::section_points(shape, std::string(name), gp_Pnt(origin[0], origin[1], origin[2]),
                                gp_Dir(normal[0], normal[1], normal[2]))) {
    result.push_back(p.X());
    result.push_back(p.Y());
    result.push_back(p.Z());
  }
  return result;
}

rust::Vec<SectionPiece> opening_curves(const geometry::Shape& shape, std::int32_t index,
                                       rust::Slice<const rust::String> faces, rust::Slice<const double> at) {
  geometry::OpeningEdges opening;
  opening.index = index;
  for (const rust::String& face : faces) {
    opening.faces.emplace_back(face);
  }
  for (std::size_t i = 0; i + 2 < at.size(); i += 3) {
    opening.at.emplace_back(at[i], at[i + 1], at[i + 2]);
  }
  rust::Vec<SectionPiece> result;
  for (const geometry::FreeEdgeCurve& c : geometry::opening_curves(shape, opening)) {
    SectionPiece piece{};
    piece.curve = convert(c.curve);
    if (!c.face.empty()) {
      piece.faces.push_back(rust::String(c.face));
    }
    result.push_back(std::move(piece));
  }
  return result;
}

rust::Vec<ModelCurve> recognised_curves(rust::Slice<const ModelCurve> curves) {
  std::vector<geometry::ModelCurve> stored;
  stored.reserve(curves.size());
  for (const ModelCurve& c : curves) {
    stored.push_back(curve_of(c));
  }
  rust::Vec<ModelCurve> result;
  for (const geometry::ModelCurve& c : geometry::recognised_curves(stored)) {
    result.push_back(convert(c));
  }
  return result;
}

} // namespace mitcad::bridge
