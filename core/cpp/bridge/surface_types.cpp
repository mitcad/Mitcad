// SPDX-License-Identifier: MIT
#include "bridge/surface_types.hpp"

#include <utility>
#include <vector>

#include "mitcad/geometry/surface_type.hpp"
#include "mitcad_bridge/kernel/surface_types.h"

namespace mitcad::bridge {

rust::Vec<FaceSurfaceTypeInfo> face_surface_types(const geometry::Shape& shape) {
  rust::Vec<FaceSurfaceTypeInfo> result;
  for (const geometry::FaceSurfaceType& type : geometry::face_surface_types(shape)) {
    FaceSurfaceTypeInfo info;
    info.surface = rust::String(geometry::surface_type_name(type.stored));
    if (type.onAnalytic()) {
      info.analytic = rust::String(geometry::surface_type_name(type.analytic));
    }
    result.push_back(std::move(info));
  }
  return result;
}

} // namespace mitcad::bridge
