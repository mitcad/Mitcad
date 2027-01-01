// SPDX-License-Identifier: MIT
#include "bridge/vertex_chamfer.hpp"

#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/vertex_chamfer.hpp"
#include "mitcad_bridge/kernel/vertex_chamfer.h"

namespace mitcad::bridge {

std::shared_ptr<geometry::Shape> vertex_chamfer(rust::Str feature, const geometry::Shape& body,
                                                rust::Slice<const VertexChamferCorner> corners) {
  std::vector<geometry::VertexChamferCorner> converted;
  converted.reserve(corners.size());
  for (const VertexChamferCorner& corner : corners) {
    geometry::VertexChamferCorner out;
    out.vertex = std::string(corner.vertex);
    out.distance = corner.distance;
    for (const VertexChamferEdge& edge : corner.edges) {
      out.edges.push_back(geometry::VertexChamferEdge{std::string(edge.edge), edge.distance});
    }
    converted.push_back(std::move(out));
  }
  return geometry::with_former_names(geometry::vertex_chamfer(std::string(feature), body, converted), body);
}

} // namespace mitcad::bridge
