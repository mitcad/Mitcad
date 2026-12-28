// SPDX-License-Identifier: MIT
#pragma once

// The faces, edges or vertices of a named shape a reference means, as one
// shape to draw (mitcad#1327: a notice's places; mitcad#7005: what a feature
// uses of another).

#include <string>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "Selection.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad {

// The faces, edges or vertices (`kind`) at these indices of `shape`: the one
// itself, several in one compound, null for none.
TopoDS_Shape bodyPart(const geometry::Shape& shape, SelectKind kind, const std::vector<int>& found);
// The same by a name as references write it; null when the shape has none.
TopoDS_Shape namedPart(const geometry::Shape& shape, SelectKind kind, const std::string& name);

} // namespace mitcad
