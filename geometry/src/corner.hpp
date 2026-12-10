// SPDX-License-Identifier: MIT
#pragma once

// Setback corners of fillets and blend corners of chamfers (P6): the corner
// face OCCT makes where three or more dressed edges meet is replaced, with
// the parts of the roundings or bevels near the vertex, by one patch
// tangent to what is left of them and to the faces. Internal to the
// geometry library.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A corner to set back: the vertex (its name in the body) and how far from
// it the roundings or bevels stop. `asked`: the distance was asked for at
// the vertex (a listed setback, mitcad#3952), not worked out.
struct Setback {
  std::string vertex;
  double distance = 0.0;
  bool asked = false;
};

// The corner faces of `dressed` (a fillet or chamfer of `body`, its faces
// named <feature>:corner(<vertex>) and <feature>:<role>(<edge>)) at the
// corners, and the parts of the roundings or bevels within a corner's
// distance of its vertex, replaced by an N-sided patch (OCCT's plate
// surface, BRepOffsetAPI_MakeFilling). `tangent` (the fillets' setback
// corners): the patch is tangent to the roundings where it replaces their
// parts. Otherwise (the chamfers' blend corners, mitcad#3693) it meets the
// bevels at an angle, as it meets the faces; where the ends of the cuts
// across the bevels lie in one plane, that plane also cuts the faces
// between the bevels (their pieces at the corner go with the hole) and the
// patch is that plane.
// The patch is named <feature>:corner(<vertex>); the rest keep their names.
// A corner whose distance was asked for (mitcad#3952) is refused in words
// (std::invalid_argument, placed at the vertex and the edge) where the
// corner faces of `dressed` reach as far from the vertex as its setback
// along one of its edges (the roundings or bevels meet each other there),
// and where an edge has such a corner at one end and a set back corner at
// the other and their two setbacks leave none of it between them.
ShapePtr setback_corners(const std::string& feature, const char* role, const Shape& body, const Shape& dressed,
                         const std::vector<Setback>& corners, bool tangent);

} // namespace mitcad::geometry::detail
