// SPDX-License-Identifier: MIT
#pragma once

// A bevel of a convex edge whose band on a flat face beside the edge runs
// into material standing on that face (mitcad#3164): a boss or a pin
// rising from the face inside its outline, nearer the edge than the bevel
// reaches along the face. The bevel takes away the material under the
// face's band, the foot of what stands there with it, so that no bevel of
// that size ends on the face there. The geometry kernel cannot build it,
// and the path past narrow faces (over_narrow_faces, fill_overflow) took
// the face for a narrow one whose far edge is the protrusion's foot: it
// built the bevel on the body with the protrusion taken away and put the
// protrusion back cut by the bevel's plane continued, leaving slivers of
// it (a block's top edges bevelled 160 across the top with two pins of
// diameter 190 standing on the bevel's contact line: both cut down to
// slivers 47.5 high). Such a bevel is refused in words before the kernel.

#include <optional>
#include <vector>

#include "end_face_dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A protrusion standing in a bevel's band: the selected edge, the flat
// face beside it the protrusion stands on, a face of the protrusion rising
// from it (each by index in the body), how far the protrusion's foot lies
// from the edge (`clear`) and how far the bevel reaches along the face
// (`reach`), in millimetres.
struct ProtrusionInBand {
  int edge = -1;
  int face = -1;
  int wall = -1;
  double clear = 0.0;
  double reach = 0.0;
};

// Where a selected edge (`owner`: a set per edge, -1 for none) is convex
// and a planar face beside it holds an inner loop (not its outer one, not
// holding the edge) with an edge concave to the face (the foot of material
// rising from the face: a boss, a pin; a hole's rim is convex) nearer the
// edge than the bevel reaches along that face (`reach`, its leg there),
// the nearest point on the selected edge within the edge (or at a vertex
// where its chain goes on to another selected edge): the one nearest its
// edge. None elsewhere, and where the geometry kernel fails to tell.
std::optional<ProtrusionInBand> protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                                                   const SectionReach& reach);

} // namespace mitcad::geometry::detail
