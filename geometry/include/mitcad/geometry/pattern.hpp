// SPDX-License-Identifier: MIT
#pragma once

// Building blocks of patterns, mirrors and Combine: the union of shapes and
// the tool solid that faces of a body bound.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The union of the shapes, their face names carried through: one shape of
// one or more solids (shapes that do not touch stay separate solids).
// Coplanar faces that meet merge, as after a Join: faces on one plane,
// cylinder, cone, sphere or torus within 1e-6 mm and 1e-9 rad that meet
// along an edge become one face holding all their names where the union
// made or changed one of them (mitcad#3825), as after a boolean operation.
// `within` (mm, 0 for none;
// mitcad#397): a union whose result is invalid (faces of the shapes that lie
// on each other only within an importer's geometric tolerance) is retried
// with the smallest fuzzy value up to `within` that gives a valid one; a
// union that works exactly stays exact.
ShapePtr unite(const std::vector<const Shape*>& shapes, double within = 0.0);

// The closed solid the named faces of a body bound together with caps
// across the openings where they meet the rest of the body: a plane, or
// where an opening does not lie in a plane the body's own surface beside it
// (mitcad#3002); the faces keep their names, the caps have none. `material`
// tells whether the solid is material of the body (a boss, to join) or
// empty space (a pocket or a hole, to cut). Throws when an opening lies
// neither in a plane nor on one surface of the body.
struct FaceTool {
  ShapePtr tool;
  bool material = true;
};

FaceTool face_tool(const Shape& body, const std::vector<std::string>& faces);

} // namespace mitcad::geometry
