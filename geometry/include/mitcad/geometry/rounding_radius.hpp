// SPDX-License-Identifier: MIT
#pragma once

// The radius of a rounding on a finished body, read and set (mitcad#8202,
// GitHub #2190; Fillet Radius).
//
// A rounding here is what the body's geometry says it is, whether a fillet
// made it or a file brought it: a face of one radius (a cylinder, a torus, or
// a blend surface whose radius is measured) between two faces it runs
// smoothly into along its sides, turning through less than a half turn from
// one to the other. The wall of a bore or a boss and the round end of a slot
// (between parallel walls, which have no edge to round) are none. Faces of one
// cylinder or torus side by side are one wall and are read whole, so a piece
// of a bore's wall is none either.
//
// Set to another radius, the rounding is taken away (its neighbours grown
// along their own surfaces until they meet, as Delete Face does) and the edge
// it leaves is rounded at the new radius: the ball rolls between the same
// faces, which stay where they are. With it come away, and are made again at
// their own radius, the roundings that roll along it (round a top's rim, over
// a rounded corner) and those it meets in a corner's patch. Every face keeps
// its name.

#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

struct Rounding {
  double radius = 0.0;
  // Whether the radius is measured across a blend surface, which follows the
  // rolling ball within the geometry kernel's approximation, and is not the
  // surface's own.
  bool measured = false;
  // The names of the faces of its tangent chain: the roundings of the same
  // radius that carry on from its ends, and the other pieces where its wall is
  // in pieces side by side, itself among them.
  std::vector<std::string> faces;
  // The ball's centre at a section of the face, and the way from it to the
  // middle of the rounding there.
  gp_Pnt centre;
  gp_Dir towards;
};

// The rounding the named face is; none for any other face. Throws where the
// body has no such face.
std::optional<Rounding> rounding_of(const Shape& body, const std::string& face);

// The body with the roundings `faces` belong to, their tangent chains with
// them, at `radius` (above). Refused in words: a face that is no rounding, a
// radius the faces beside it leave no room for, and roundings met there that
// cannot be made again with it. The body is left as it is.
ShapePtr set_rounding_radius(const std::string& feature, const Shape& body, const std::vector<std::string>& faces,
                             double radius);

} // namespace mitcad::geometry
