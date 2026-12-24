// SPDX-License-Identifier: MIT
#include "bridge/flatten.hpp"

#include <stdexcept>
#include <string>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/flatten.hpp"
#include "mitcad_bridge/kernel/flatten.h"

namespace mitcad::bridge {

FlattenedNet flatten_faces(rust::Str feature, const geometry::Shape& body, rust::Slice<const rust::String> faces,
                           rust::Slice<const rust::String> cut_edges, rust::Slice<const double> seam, bool on_xy) {
  geometry::FlattenInput input;
  for (const rust::String& face : faces) {
    input.faces.emplace_back(face);
  }
  for (const rust::String& edge : cut_edges) {
    input.cut_edges.emplace_back(edge);
  }
  if (seam.size() == 3) {
    input.seam = gp_Pnt(seam[0], seam[1], seam[2]);
  } else if (!seam.empty()) {
    throw std::invalid_argument("flatten: a point of three numbers");
  }
  input.on_xy = on_xy;
  const geometry::Flattened flattened = geometry::flatten_faces(std::string(feature), body, input);
  FlattenedNet net;
  net.body = flattened.body;
  for (const geometry::FlattenFold& fold : flattened.folds) {
    net.fold_edges.push_back(rust::String(fold.edge));
    net.fold_angles.push_back(fold.angle);
  }
  return net;
}

} // namespace mitcad::bridge
