// SPDX-License-Identifier: MIT
#include "bridge/geometry_check.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad_bridge/kernel/geometry_check.h"

namespace mitcad::bridge {
namespace {

std::array<double, 3> xyz(const gp_Pnt& p) { return {p.X(), p.Y(), p.Z()}; }

// The names into `names`, those without one counted in `unnamed`.
void add_names(const std::vector<std::string>& found, rust::Vec<rust::String>& names, std::uint32_t& unnamed) {
  for (const std::string& name : found) {
    if (name.empty()) {
      ++unnamed;
    } else {
      names.push_back(rust::String(name));
    }
  }
}

} // namespace

GeometryCheckInfo check_geometry(const geometry::Shape& shape, const GeometryCheckParams& params) {
  geometry::GeometryCheckLimits limits;
  limits.gap = params.gap;
  limits.small = params.small;
  limits.intersections = params.intersections;
  const geometry::GeometryCheck checked = geometry::check_geometry(shape, limits);
  GeometryCheckInfo info{};
  info.solid = checked.solid;
  info.valid = checked.valid;
  info.intersections_failed = checked.intersections_failed;
  info.faces = static_cast<std::uint32_t>(checked.faces);
  info.edges = static_cast<std::uint32_t>(checked.edges);
  info.vertices = static_cast<std::uint32_t>(checked.vertices);
  for (int k = 0; k < geometry::kCheckKinds; ++k) {
    info.kinds.push_back(rust::String(geometry::check_kind_word(static_cast<geometry::CheckKind>(k))));
    info.counts.push_back(static_cast<std::uint32_t>(checked.counts[static_cast<std::size_t>(k)]));
  }
  // Whether an opening can be named: by the faces along it.
  const auto named_opening = [&checked](int opening) {
    return opening >= 0 && static_cast<std::size_t>(opening) < checked.openings.size() &&
           !checked.openings[static_cast<std::size_t>(opening)].faces.empty();
  };
  for (const geometry::OpeningName& opening : checked.openings) {
    OpeningNameInfo name{};
    for (const std::string& face : opening.faces) {
      name.faces.push_back(rust::String(face));
    }
    name.index = static_cast<std::uint32_t>(opening.index);
    info.openings.push_back(std::move(name));
  }
  for (const geometry::CheckFinding& finding : checked.findings) {
    GeometryFindingInfo item{};
    item.kind = rust::String(geometry::check_kind_word(finding.kind));
    item.severity = rust::String(geometry::check_severity_word(finding.severity));
    item.part = rust::String(geometry::check_part_word(finding.part));
    std::uint32_t unnamed = 0;
    std::vector<std::string> faces;
    for (const int f : finding.faces) {
      const geometry::NameList& names = shape.face_names(f);
      faces.push_back(names.empty() ? std::string() : names.front());
    }
    add_names(faces, item.faces, unnamed);
    // Free edges have no names: an opening's are named by its loop, the
    // others each by its opening and middle.
    item.opening = named_opening(finding.opening) ? finding.opening : -1;
    std::vector<std::string> edges;
    for (const int e : finding.edges) {
      const bool by_opening =
          item.opening >= 0 ||
          std::any_of(finding.free_edges.begin(), finding.free_edges.end(),
                      [e, &named_opening](const geometry::FreeEdgeName& free_edge) {
                        return free_edge.edge == e && named_opening(free_edge.opening);
                      });
      if (shape.edge_name(e).empty() && by_opening) {
        continue;
      }
      edges.push_back(shape.edge_name(e));
    }
    add_names(edges, item.edges, unnamed);
    for (const geometry::FreeEdgeName& free_edge : finding.free_edges) {
      if (named_opening(free_edge.opening)) {
        item.free_edges.push_back(
            FreeEdgeInfo{static_cast<std::uint32_t>(free_edge.opening), xyz(free_edge.middle)});
      }
    }
    std::vector<std::string> vertices;
    for (const int v : finding.vertices) {
      vertices.push_back(shape.vertex_name(v));
    }
    add_names(vertices, item.vertices, unnamed);
    item.unnamed = unnamed;
    item.value = finding.value;
    item.largest = finding.largest;
    item.closed = finding.closed;
    item.at = xyz(finding.at);
    item.from = xyz(finding.from);
    item.to = xyz(finding.to);
    item.bounds = finding.box;
    item.detail = rust::String(finding.detail);
    info.findings.push_back(std::move(item));
  }
  return info;
}

BodyGapsInfo check_gaps_between(const ShapeList& shapes, rust::Slice<const GapPlacement> places,
                                const GeometryCheckParams& params) {
  geometry::GeometryCheckLimits limits;
  limits.gap = params.gap;
  limits.small = params.small;
  limits.intersections = params.intersections;
  std::vector<geometry::Affine> affines;
  affines.reserve(places.size());
  for (const GapPlacement& place : places) {
    geometry::Affine affine;
    for (std::size_t r = 0; r < 3; ++r) {
      for (std::size_t c = 0; c < 3; ++c) {
        affine.linear[r][c] = place.linear[3 * r + c];
      }
      affine.translation[r] = place.translation[r];
    }
    affines.push_back(affine);
  }
  const std::vector<std::shared_ptr<geometry::Shape>>& bodies = shapes.items();
  const geometry::BodyGaps checked = geometry::check_gaps_between(bodies, affines, limits);
  BodyGapsInfo info{};
  info.found = static_cast<std::uint32_t>(checked.found);
  for (const std::vector<geometry::OpeningName>& openings : checked.openings) {
    BodyOpeningsInfo body{};
    for (const geometry::OpeningName& opening : openings) {
      OpeningNameInfo name{};
      for (const std::string& face : opening.faces) {
        name.faces.push_back(rust::String(face));
      }
      name.index = static_cast<std::uint32_t>(opening.index);
      body.openings.push_back(std::move(name));
    }
    info.openings.push_back(std::move(body));
  }
  // An edge by its name; one without, by its opening when that can be
  // named (by the faces along it); else counted unnamed.
  const auto side_of = [&bodies, &checked](const geometry::GapSide& side) {
    GapSideInfo out{};
    out.body = static_cast<std::uint32_t>(side.body);
    const geometry::Shape& body = *bodies.at(static_cast<std::size_t>(side.body));
    const std::string& name = body.edge_name(side.edge);
    const std::vector<geometry::OpeningName>& openings = checked.openings.at(static_cast<std::size_t>(side.body));
    const int opening = side.free_edge.opening;
    if (!name.empty()) {
      out.edges.push_back(rust::String(name));
    } else if (opening >= 0 && static_cast<std::size_t>(opening) < openings.size() &&
               !openings[static_cast<std::size_t>(opening)].faces.empty()) {
      out.free_edges.push_back(FreeEdgeInfo{static_cast<std::uint32_t>(opening), xyz(side.free_edge.middle)});
    } else {
      out.unnamed = 1;
    }
    return out;
  };
  for (const geometry::BodyGap& gap : checked.gaps) {
    BodyGapInfo item{};
    item.first = side_of(gap.sides[0]);
    item.second = side_of(gap.sides[1]);
    item.value = gap.value;
    item.largest = gap.largest;
    item.from = xyz(gap.from);
    item.to = xyz(gap.to);
    item.from_in_first = xyz(gap.from_in_first);
    item.to_in_first = xyz(gap.to_in_first);
    item.bounds = gap.box;
    info.gaps.push_back(std::move(item));
  }
  return info;
}

} // namespace mitcad::bridge
