// SPDX-License-Identifier: MIT
#pragma once

// A taper whose leaned walls meet or vanish within the extrusion
// (mitcad#1851): a slot or a gap that a widening taper closes, a hole it
// fills, a narrow part a narrowing taper eats away. OCCT's draft leans
// each wall where it is and never changes the topology, so there its
// walls cross into an invalid shell; here the section at each height is
// the profile offset by the height times the taper's tangent with mitred
// corners (each edge's offset, the corners joined as the leaned planes of
// a draft meet), its topology changing where it does. Internal to the
// geometry library (sweep.cpp's tapered() uses it, where the profile is not
// of lines alone or its moving front does not give the taper,
// taper_front.hpp).

#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace mitcad::geometry::detail {

// The prism `solid` tapered by `angle` (see ExtrudeSide::taper: a positive
// angle moves every loop away from the material by h tan(angle) at the
// height h above the neutral plane, along `pull`) with its topology events
// resolved. `near` is the face of its cap on the neutral plane, the faces
// not `leaned` its caps.
//
// Built as the prism and the bands each wall sweeps on its way: every
// edge of the cap sweeps a wedge between its wall and the wall leaned (a
// band of the wall's offsets at each height up the prism; an arc's offset
// toward its centre ends at the centre, where the arc vanishes), and
// every corner where the walls' offsets part a pyramid on the corner whose
// sides lie in the two walls' leaned planes (the mitre). A widening taper
// is the prism with them all (fused: where two walls meet, their wedges
// meet and the gap between them fills from that height on), a narrowing
// one the prism without them (cut: a narrow part both of whose walls
// sweep through it ends where they meet). Faces in one plane or surface
// are merged; the leaned walls carry the names of the prism's walls, the
// caps theirs. A narrowing cut is tried with the bands as many tools, then
// as their union. Each result is checked with points well inside the bands
// (mitcad#3000): a narrowed solid holding one, or a widened one missing
// one, is not taken (a cut by many tools gave back the prism unchanged, a
// valid solid reaching the far end). Null where a piece or every boolean
// fails, or no result is a valid solid that holds the bands as it must.
// Throws std::invalid_argument (taper_vanishes_error)
// when a narrowing taper leaves nothing of the profile reaching the
// prism's far end. A widening taper never closes the profile: a fuse with
// no solid or one falling short of the far end is a failed boolean, tried
// again with the tolerance and else null, for the caller to explain
// (mitcad#3055).
ShapePtr resolved_taper(const Shape& solid, const std::vector<bool>& leaned, int near, const gp_Pln& neutral,
                        const gp_Dir& pull, double angle);

// The message of a taper that closes the whole profile before the end of
// the extrusion (placed_error: the words, the heights for agents, the
// middles of the profile's edges as places). The message alone is
// KernelError::TAPER_CLOSES_PROFILE in core/model-base, which lists it
// for the translations.
std::string taper_vanishes_error(const Shape& solid, int near, double angle, double height, double reached);

// The message of a taper that closes part of the profile on its way where
// that could not be built (mitcad#1854): the words, KernelError::
// TAPER_CLOSES_PART in core/model-base, and `detail` for agents.
std::string taper_closes_part(const std::string& detail, const std::vector<ErrorPlace>& places);

// The message of a wrapped emboss's narrowing taper that closes the whole
// profile before the emboss's depth (mitcad#3868): the words, KernelError::
// TAPER_CLOSES_EMBOSS in core/model-base, which say what to change (the
// Depth smaller or the Taper Angle closer to zero), and `detail` for agents
// (the top's collapse naming the region, how far the profile reaches).
std::string taper_closes_emboss(const std::string& detail, const std::vector<ErrorPlace>& places);

// With MITCAD_TAPER_TRACE set, a line `taper-trace: <seconds> s: <what>`
// on stderr, as the tapered extrusion's own trace writes them (sweep.cpp,
// mitcad#4778), the seconds since the first such line: the parts of a
// failed taper's explanation (taper_closure) and of resolved_taper, so that
// a slow one's log says which part took its time (mitcad#5043). Each step
// of resolved_taper that refuses what it built says why in a line
// `resolved taper (<n> loops): rejected: <why>` (mitcad#5995).
void taper_trace(const std::string& what);

} // namespace mitcad::geometry::detail
