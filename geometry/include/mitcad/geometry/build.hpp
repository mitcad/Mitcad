// SPDX-License-Identifier: MIT
#pragma once

// The BUILD tab's derived parts (mitcad#375): a library part's bodies
// copied into a design under the names of the feature that copies them.

#include <map>
#include <string>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The shape with its faces renamed and its B-rep shared: a face name found
// in `renames` (matched whole, "#k" included) takes the name it maps to;
// every other name n becomes "<prefix>(n)", or stays when `prefix` is empty.
ShapePtr rename_faces(const Shape& shape, const std::string& prefix,
                      const std::map<std::string, std::string>& renames);

// The names the shape carries, each once, sorted: its faces' and those its
// open edges and free curves carry of their own (naming.hpp's
// make_open_edge_name, make_curve_name).
NameList carried_names(const Shape& shape);

// The shape with every carried name replaced by the one it maps to and its
// B-rep shared (mitcad#6081: a copied feature's result under the copy's
// names). What was measured of the shape is kept. Throws for a carried name
// that is not in `renames`. The shape is left as it is.
ShapePtr with_carried_names(const Shape& shape, const std::map<std::string, std::string>& renames);

} // namespace mitcad::geometry
