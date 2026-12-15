// SPDX-License-Identifier: MIT
#pragma once

// Seams moved away from a tool body (mitcad#3678).
//
// A face that goes once round an axis (the side of a revolved profile, a
// cylinder, cone, sphere or torus between two boundary loops that each go
// round the axis) has a seam edge: the line where its surface closes on
// itself, which the face uses on both of its sides. A tool body whose face
// lies on such a face across that line (the foot of an emboss or rib
// turned there by a Circular Pattern, a face of the body copied onto
// itself a quarter turn away) leaves the geometry kernel's boolean an
// invalid result: it takes the seam for an edge lying on the tool's face
// and builds the faces on both sides of it wrong (invalid_result.hpp's
// tool_along_seam). The same boolean with the face's seam elsewhere is
// right: the face is the same set of points whichever line of it is the
// seam. The boolean (boolean.cpp's run_operation) makes an exact join, cut
// or intersection whose result is invalid again on the bodies with such
// seams moved away from the tool body, before it refuses.

#include <string>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A copy of `target` whose faces that go once round an axis (above) and
// whose seam the tool body comes within kNearSeam of have the seam moved
// to the middle of the widest range of angles about the axis that neither
// the tool body nor the face's own holes reach: the face rebuilt on its
// surface turned about the axis by that angle (the same points,
// parameterized from there on), the edges of its two loops where the new
// seam meets them split in two (in the neighbouring faces too), the old
// seam edge gone, the faces' names kept. Null when no face is such, or
// none could be rebuilt valid (a face with a hole across every free
// angle, a loop that does not go round the axis once, a tool round the
// axis).
ShapePtr seams_moved_from(const Shape& target, const Shape& tool);

// (mitcad#4417) A copy of `body` whose faces that go once round an axis
// and have, beside their seam edge, an edge they use once lying along the
// seam's line (a cylinder or a drafted cylinder's cone cut flat along that
// line down to a step: the seam below the step, the cut's edge above it,
// one vertex between them) have the seam moved away from that edge as
// seams_moved_from moves it from a tool body. The geometry kernel's wall
// of such a body (Shell) failed with either face at the cut removed: the
// offset of the step and the cut face moves the corner off the line, and
// the wall's edges crossed the seam at the vertex they all share. The edge
// runs along the line (mitcad#4918): a speck of an edge across it at the
// seam's end (an arc of a boss's foot under a tenth of a micrometre long,
// where the boss touches a closed side at the side's closing point) is no
// such edge; moved for it, the boss's seam left the kernel's Rounded wall
// invalid. Null when no face is such or none could be rebuilt.
ShapePtr seams_moved_from_lone_edges(const Shape& body);

// (mitcad#4662) A copy of `body` whose faces that go once round an axis
// and have their own edges within `distance` of their seam (a notch cut
// into the rim of a half torus a fraction of a millimetre from the seam,
// or across it, splitting the seam in two) have the seam moved, as
// seams_moved_from moves it from a tool body, to the free angle nearest a
// quarter turn from those edges, and the edges that meet at the old seam's
// vertices joined where two between the same two faces continue each
// other there (a rim edge shorter than the wall left between the old
// seam's end and the notch's corner is gone). The seam may be in pieces:
// the face's other edges then close into its two loops end to end. A seam
// is an edge the face uses twice, on p-curves a turn apart, not any edge
// with two p-curves on the surface (a rim between two faces on one torus
// surface has them too). The geometry
// kernel's closed inward offset of such a body (Shell, the wall `distance`
// thick) failed: the notch's wall, offset, grows across the seam. The
// same body with the seam a quarter turn away is shelled; with the seam on
// the opposite side it was not shown to be. Before the seams move, two
// faces on one surface round an axis, without seams, that meet only along
// the surface's line at u = 0 are made one (rebuilt on the surface turned
// to an angle neither reaches, the edges at the line's ends joined, both
// faces' names on it): Offset Face's cell, cut through by the notch beside
// the seam, leaves its band split there into a face and a strip between
// the notch and the line narrower than the wall. Null when nothing was
// merged or moved. With `trace`, a line for each merge and each face looked at
// (its surface, its seam's pieces, the edges found near it, where the seam
// went or why it could not be moved) is added to it.
ShapePtr seams_moved_from_near_edges(const Shape& body, double distance, std::string* trace = nullptr);

} // namespace mitcad::geometry::detail
