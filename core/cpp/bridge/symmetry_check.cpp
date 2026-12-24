// SPDX-License-Identifier: MIT
#include "bridge/symmetry_check.hpp"

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/symmetry_check.hpp"
#include "mitcad_bridge/kernel/symmetry_check.h"

namespace mitcad::bridge {
namespace {

std::uint8_t class_code(geometry::SymmetryClass symmetry) {
  switch (symmetry) {
  case geometry::SymmetryClass::Symmetric:
    return 0;
  case geometry::SymmetryClass::Asymmetric:
    return 1;
  case geometry::SymmetryClass::Unique:
    break;
  }
  return 2;
}

gp_Dir plane_normal(double x, double y, double z) {
  const double length = std::sqrt(x * x + y * y + z * z);
  if (!(length > 0.0) || !std::isfinite(length)) {
    throw std::invalid_argument("the plane of symmetry has no normal");
  }
  return gp_Dir(x / length, y / length, z / length);
}

} // namespace

rust::Vec<SymmetryFace> symmetry_faces(const geometry::Shape& shape, std::array<double, 3> origin,
                                       std::array<double, 3> normal, double tolerance) {
  const std::vector<geometry::FaceSymmetry> found = geometry::symmetry_check(
      shape, gp_Pnt(origin[0], origin[1], origin[2]), plane_normal(normal[0], normal[1], normal[2]), tolerance);
  rust::Vec<SymmetryFace> result;
  result.reserve(found.size());
  for (const geometry::FaceSymmetry& face : found) {
    result.push_back(SymmetryFace{static_cast<std::size_t>(face.face), class_code(face.symmetry)});
  }
  return result;
}

SymmetryPlane symmetric_plane(const geometry::Shape& shape, std::array<double, 3> origin,
                              rust::Slice<const double> normals, double tolerance) {
  std::vector<gp_Dir> planes;
  for (std::size_t i = 0; i + 2 < normals.size(); i += 3) {
    planes.push_back(plane_normal(normals[i], normals[i + 1], normals[i + 2]));
  }
  const geometry::SymmetricPlane found =
      geometry::symmetric_plane(shape, gp_Pnt(origin[0], origin[1], origin[2]), planes, tolerance);
  return SymmetryPlane{static_cast<std::int32_t>(found.plane), found.tested, found.ran_out};
}

rust::Vec<double> faces_centroid(const geometry::Shape& shape, rust::Str face) {
  const std::vector<int> found = shape.find_faces(std::string(face));
  if (found.empty()) {
    throw std::invalid_argument("the body has no face " + std::string(face));
  }
  const gp_Pnt centroid = geometry::faces_centroid(shape, found);
  rust::Vec<double> xyz;
  xyz.push_back(centroid.X());
  xyz.push_back(centroid.Y());
  xyz.push_back(centroid.Z());
  return xyz;
}

} // namespace mitcad::bridge
