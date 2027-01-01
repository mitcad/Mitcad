// SPDX-License-Identifier: MIT
#pragma once

// Drafts whose sides meet at the opposite face (mitcad#8035). Internal to
// the geometry library.
//
// The geometry kernel's draft gives each drafted face its new surface and
// keeps the body's faces, edges and corners, so a face cannot shrink to
// nothing: a block whose four sides lean in until they meet in a point (a
// pyramid) or a ridge (a roof) at the block's top was refused. The top is
// then lowered first, halfway to whatever else its sides hold, where the
// drafted sides still leave some of it; the kernel drafts that body; and the
// top is taken away, its sides carried on along their own planes to the
// point or the ridge where these planes meet. Nothing is approximated: the
// drafted planes are the ones the angle asks for, and how far the top was
// lowered leaves no trace in the result.
//
// The face that vanishes (the cap) is flat, every face across its edges is
// flat, drafted or not (a gable roof's ends stay upright), and at each of
// its corners one more edge runs off between the two sides there, all to the
// same side of the cap: a block's top, or a pocket's floor.

#include <map>
#include <optional>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "draft_cutouts.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The faces a draft tilts, each with the plane it turns about.
using DraftHinges = std::map<int, gp_Pln>;

// The hinges of a draft of `faces`, each about its plane of `neutrals`: the
// faces and, as the kernel takes them along, their tangent chains.
DraftHinges draft_hinges(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals);

// The draft of `faces` of `body` by `angle` (radians) where the tilted
// planes meet at a face the draft leaves, within 0.000001 mm of its plane
// (an angle a formula gives with a rounding error): that face taken away as
// above, the others under their names. `draft` makes the draft of the body
// with such faces lowered. None where no face vanishes so. Throws
// std::runtime_error where the sides cannot be carried on to their meeting.
std::optional<ShapePtr> draft_to_meeting(const Shape& body, const std::vector<int>& faces, const DraftHinges& hinges,
                                         const gp_Dir& pull, double angle, const DraftOf& draft);

// A draft too steep for a face it leaves: sides of `face` meet before they
// reach it.
struct SidesMeetTooSoon {
  int face = -1;
  // The largest angle (degrees, rounded down to a ten-thousandth, without
  // its sign) at which they do not; none where that rounds to nothing.
  std::optional<double> largest;
};

// Such a face of a draft that failed, the one that allows the smallest
// angle; none where the angle is not too steep for any.
std::optional<SidesMeetTooSoon> sides_meet_too_soon(const Shape& body, const DraftHinges& hinges, const gp_Dir& pull,
                                                    double angle);

} // namespace mitcad::geometry::detail
