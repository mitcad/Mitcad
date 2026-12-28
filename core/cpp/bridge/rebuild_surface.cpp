// SPDX-License-Identifier: MIT
#include "bridge/rebuild_surface.hpp"

#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/rebuild_surface.hpp"
#include "mitcad_bridge/kernel/rebuild_surface.h"

namespace mitcad::bridge {

RebuiltBody rebuild_surface(const geometry::Shape& body, rust::Slice<const rust::String> faces, double tolerance,
                            std::int32_t degree, std::int32_t spans_u, std::int32_t spans_v,
                            std::uint8_t continuity) {
  std::vector<std::string> names;
  for (const rust::String& face : faces) {
    names.emplace_back(face);
  }
  geometry::SurfaceRebuild rebuild;
  rebuild.tolerance = tolerance;
  rebuild.degree = degree;
  rebuild.spans_u = spans_u;
  rebuild.spans_v = spans_v;
  switch (continuity) {
  case 0:
    rebuild.continuity = geometry::Continuity::G0;
    break;
  case 1:
    rebuild.continuity = geometry::Continuity::G1;
    break;
  case 2:
    rebuild.continuity = geometry::Continuity::G2;
    break;
  default:
    throw std::invalid_argument("unknown continuity " + std::to_string(continuity));
  }
  const geometry::RebuiltSurface rebuilt = geometry::rebuild_surface(body, names, rebuild);
  RebuiltBody result;
  result.body = rebuilt.body;
  for (const geometry::RebuiltFace& face : rebuilt.faces) {
    RebuiltFaceData row;
    row.outcome = 1;
    row.face = rust::String(face.face);
    switch (face.outcome) {
    case geometry::RebuildOutcome::Rebuilt:
      row.outcome = 0;
      break;
    case geometry::RebuildOutcome::OtherSurface:
      row.outcome = 1;
      break;
    case geometry::RebuildOutcome::Fewest:
      row.outcome = 2;
      break;
    case geometry::RebuildOutcome::NoneWithin:
      row.outcome = 3;
      break;
    }
    row.before = {face.before_u, face.before_v};
    row.after = {face.after_u, face.after_v};
    row.deviation = face.deviation;
    row.at = {face.at.X(), face.at.Y(), face.at.Z()};
    result.faces.push_back(std::move(row));
  }
  return result;
}

} // namespace mitcad::bridge
