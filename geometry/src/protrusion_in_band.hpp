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
//
// mitcad#3267 widened it: the face beside the edge may be curved (a boss
// on a cylinder's side within the bevel of its rim), and the material may
// meet the face tangentially (a pin whose foot is rounded: its loop's edge
// is tangent to the face, the rounding rising out of the face's surface
// beside it). A rounding (fillet) whose band holds such material is built
// as if the material were not there, the material joined again whole, its
// faces grown down to the rounding (over_cutouts, mitcad#311), or refused
// in words; never past narrow faces with the material cut away.

#include <optional>
#include <vector>

#include "end_face_dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// How near the selected edge a rounded foot counts as touching it
// (mitcad#3944), in millimetres.
inline constexpr double kFootTouching = 1.0e-3;

// How far past a bevel's reach along a face a loop may lie from its edge
// and still count as the far edge of a strip the bevel takes whole
// (mitcad#4420: the strip exactly as wide as the bevel), in millimetres.
inline constexpr double kLedgeSlack = 1.0e-3;

// A protrusion standing in a bevel's band: the selected edge, the face
// beside it the protrusion stands on, a face of the protrusion rising
// from it (each by index in the body), how far the protrusion's foot lies
// from the edge (`clear`) and how far the bevel reaches along the face
// (`reach`), in millimetres.
struct ProtrusionInBand {
  int edge = -1;
  int face = -1;
  int wall = -1;
  double clear = 0.0;
  double reach = 0.0;
  // Whether every piece of material found in a band meets its face
  // tangentially (a rounded foot rising out of the face's surface, none
  // with a sharp, concave foot) and touches the selected edge (its foot
  // within kFootTouching of it), mitcad#3944: a rounding's ball can roll on
  // from the face onto such a foot, as onto a face that goes on from it.
  // (A rounded foot farther in is what mitcad#3267 refuses: the rounding
  // would cut it.)
  bool rounded_feet_at_edge_only = false;
};

// Where a selected edge (`owner`: a set per edge, -1 for none) is convex
// and a face beside it (of any surface) holds an inner loop (not its outer
// one, not holding the edge) with an edge concave to the face, or tangent
// to it with the face beyond rising out of its surface beside the edge
// (the foot of material rising from the face: a boss, a pin, sharp or with
// a rounded foot; a hole's rim, sharp or rounded, falls away) nearer the
// edge than the dressup reaches along that face (`reach`: a bevel's leg
// there, a rounding's contact), measured straight in space, the nearest
// point on the selected edge within the edge (or at a vertex where its
// chain goes on to another selected edge, or of a closed edge): the one
// nearest its edge. None elsewhere, and where the geometry kernel fails to
// tell. With `partial_only` (a rounding's, mitcad#3267), a loop that comes
// within that reach all along the edge (sampled a little in from its ends)
// is left out: its material is a wall beyond a narrow ledge, which the
// rounding's way past narrow faces rolls the ball onto (a spike's foot
// round a block's top, mitcad#2352), not a boss standing beside a part of
// the edge.
//
// With `ledge_chain` (a bevel's, mitcad#4420), a loop that comes no farther
// than the bevel reaches along the face from every point of every selected
// edge of the face joined end to end with the edge (its chain on that face,
// the edge itself with it) is left out too: its material is a rim beyond a
// narrow strip all along the bevelled chain (a band's bottom face 0.5 wide
// above a rim, its edges bevelled 0.5 across the whole strip: at the band's
// rounded corners the rim's sharp corner stands nearer the edge than the
// bevel reaches), which the bevel meets as a narrow face's far edge, not a
// boss standing beside a part of the chain. The same whichever way the
// chain's edges are given: each listed, or its straight edges with their
// tangent chain (the curved ones then never reach the check).
std::optional<ProtrusionInBand> protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                                                   const SectionReach& reach, bool partial_only = false,
                                                   bool ledge_chain = false);

} // namespace mitcad::geometry::detail
