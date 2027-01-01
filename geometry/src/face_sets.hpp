// SPDX-License-Identifier: MIT
#pragma once

// Fillet's sets of picked faces (mitcad#8064): which of the faces' edges a
// set rounds (Topology) and how a variable radius tapers along a picked
// face. Both are worked out once, on the fillet's own input, before anything
// is built: the sets that come out name their edges one by one, so that every
// way the fillet is built after that (groups rounded apart, working copies)
// has the same edges and radii.
//
// Topology: FaceEdges::Outside takes the convex edges of the set's faces,
// Inside the concave ones, by the angle at the middle of each edge
// (EdgeContinuations::convexity, as the geometry kernel types its contours).
// Edges the set names itself are rounded either way. An edge between tangent
// faces is neither. An edge whose kind cannot be told is refused, never left
// out.
//
// Taper: a variable set of faces with a start vertex whose edges make several
// chains (the sides of a face that meet at its corners). The longest chain
// from the start vertex gives the direction. A chain that runs more across it
// than along it keeps one radius, so all its corners lie at one position; the
// corners' positions along the direction, 0 at the start vertex's end and 1 at
// the far end, give each corner one radius of the set's law, and every chain
// runs between the radii of its two ends. Roundings that meet at a corner so
// have the same radius there, and each side narrows the same way. On a face of
// four sides both long sides run from the start to the end radius, and the
// short ones have the start radius at one end and the end radius at the other.
// A chain that turns back along the direction (the two long sides of a wing's
// end, which run into each other round its blunt trailing edge) has the radius
// of its turn there, a joint inside it, and follows the law on each leg; the
// turn of the longest chain is then the far end.
//
// Refused in words (std::invalid_argument): no edge of the kind asked for, a
// start vertex that is no corner of the edges or lies between the ends of the
// face, two equally long sides at it, a rim closed in itself among the
// chains, a side that would have a radius of zero all along, and one of zero
// where a chain turns.
//
// One chain alone (open or closed) is left to the rules of a variable chain.

#include <functional>
#include <optional>
#include <vector>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The radius of a variable set at a position (0 to 1) of its law.
using SetLaw = std::function<double(const FilletSet&, double)>;

// The sets with their faces' edges chosen and their tapers shared out, as
// above; none where no set asks for either.
std::optional<std::vector<FilletSet>> face_sets(const Shape& body, const std::vector<FilletSet>& sets,
                                                const SetLaw& law);

// The chains whose radii face_sets shares out along picked faces, each as its
// edges, for the names of their roundings (named_along_chain, dressup.cpp).
// Without the faces all of whose chains end at the start vertex: those were
// built before tapers were shared out too, each chain by the set's own law,
// and saved designs hold the names their roundings had. For sets face_sets
// has accepted; it throws as that does.
std::vector<std::vector<int>> tapered_chains(const Shape& body, const std::vector<FilletSet>& sets);

// The body's `edges` in the geometry kernel's contours over them: each
// smooth chain of theirs, in the order of its first edge.
std::vector<std::vector<int>> smooth_chains(const Shape& body, const std::vector<int>& edges);

} // namespace mitcad::geometry::detail
