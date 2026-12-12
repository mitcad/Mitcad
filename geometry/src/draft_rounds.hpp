// SPDX-License-Identifier: MIT
#pragma once

// Drafts whose tangent chain runs into roundings (mitcad#2971). Internal
// to the geometry library.
//
// With the tangent chain a draft tilts the faces joined smoothly to the
// selected ones as well. The geometry kernel tilts such a face only where
// it runs along the pull direction (a plane through it, a cone about an
// axis along it, a cylinder or a side extruded along a direction closer
// to it than to the fixed plane: mitcad#3597), as it tilts the selected
// faces: about its section by the fixed plane. A rounding along
// a drafted face's edge (the round between a drafted side and the top, a
// rolling-ball blend) has no such section: tilted with the side it stays
// a rounding of the same radius between the drafted side and the face on
// its other side, which does not tilt. So the draft takes such roundings
// away first (their neighbours grown along their own surfaces until they
// meet, as Delete Face does), drafts the faces, and rounds the edges where
// the roundings were again, each with its own radius, its faces named as
// the rounding's were.

#include <optional>
#include <string>
#include <vector>

#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A cylinder or a side extruded along a direction whose cosine with the
// pull direction is above this runs closer to the pull direction than to
// the fixed plane (less than 45 degrees off it): the geometry kernel's
// draft tilts it about its section by the fixed plane (port patch 3597,
// which refuses the others with the same bound), and the tangent chain
// takes it as a side of the drafted wall, not as a rounding (mitcad#3597).
// The bound is the one between running along the pull and running across
// it; a rounding along a rim runs square to the pull, an extruded
// outline's rounded end drafted about a plane sloped less than 45 degrees
// along it.
constexpr double kSideAlongPull = 0.70710678118654752440; // sqrt(1/2)

// The roundings of a draft's tangent chain, taken away.
struct DraftRounds {
  // The body without them, its faces named after the input's.
  ShapePtr sharp;
  // The selected faces in `sharp` (indices).
  std::vector<int> faces;
  struct Round {
    // The rounding's face names, and its radius (mm).
    NameList names;
    double radius = 0.0;
    // The names of the faces on its two sides (each face's names).
    std::vector<NameList> sides;
  };
  std::vector<Round> rounds;
};

// The roundings a draft of `faces` of `body` along `pull` takes along
// through its tangent chain: faces joined smoothly to the chain (the
// selected faces and the faces joined smoothly to them that run along the
// pull direction) that do not run along it themselves, each a rounding of
// one radius between two faces it meets smoothly along its sides; the
// body with them taken away. None when the chain holds no such face. Throws
// a std::runtime_error saying why in words where such a face is no
// rounding of one radius, or the roundings cannot be taken away.
std::optional<DraftRounds> draft_rounds(const Shape& body, const std::vector<int>& faces, const gp_Dir& pull);

// The drafted body (`drafted`, the draft of `rounds.sharp`) with the edges
// where the roundings were rounded again: each rounding's edges between
// the faces named as its two sides, at its radius, the new faces named
// as the rounding was. Throws a std::runtime_error saying why in words
// where they cannot be rounded.
ShapePtr round_again(const Shape& drafted, const DraftRounds& rounds);

// The faces a draft of `faces` of `body` along `pull` moves through its
// tangent chain: the chain (the selected faces and the faces joined
// smoothly to them that run along the pull direction) and the roundings
// beyond its smooth edges, which are made again (indices, sorted). Not the
// faces beyond the roundings (the top a rounded rim runs into), which the
// draft leaves where they are (mitcad#3115).
std::vector<int> drafted_chain(const Shape& body, const std::vector<int>& faces, const gp_Dir& pull);

// The directions along which a face stored as a B-spline surface is
// extruded (mitcad#4457): along one of its parameters each row of poles
// lies on one line within the face's tolerance, all the lines parallel and
// running the same way, a rational surface's weights one row's times one
// column's: the form in which a file stores an extruded side, which the
// geometry kernel's draft tilts as the extrusion it is (port patch 4457,
// the same rule). One direction (two for a planar patch, linear both
// ways); none for any other face.
std::vector<gp_Dir> bspline_extrusion_directions(const TopoDS_Face& face);

} // namespace mitcad::geometry::detail
