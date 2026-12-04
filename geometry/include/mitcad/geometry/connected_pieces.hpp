// SPDX-License-Identifier: MIT
#pragma once

// The separate pieces of a body (mitcad#3208): what Split Body's Separate
// Pieces keeps some of, without a splitting tool, such as an imported part
// whose reference sheet came in with its solid in one body, or a body of
// several solids. Read only: the body is not modified.

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The pieces the shape is already made of, each a shape of its own with
// its faces' names, where it is in the shape (the placements of the
// compounds above it applied), in a deterministic geometric order:
//   - each solid, also each solid of a compound solid;
//   - each group of shells and faces outside solids that are joined
//     through shared edges (a sheet): the shell or face itself when the
//     group has one, else a compound of them.
// Edges, wires and vertices outside faces are no piece. A shape of one
// solid gives that solid; a shape without faces gives none.
std::vector<ShapePtr> connected_pieces(const Shape& shape);

} // namespace mitcad::geometry
