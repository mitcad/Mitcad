// SPDX-License-Identifier: MIT
#pragma once

// A jog where a tangent chain breaks (mitcad#5169). A drawing that closes
// its outline a hundredth of a micrometre short of its start (an SVG path's
// last Bézier piece ending 10 to 23 nm from the path's start, closed by
// `z`) gives a pocket or boss extruded from it a band of a wall that thin
// across the outline, with an edge that short on the top and the floor
// running across the rim. The rim runs on smoothly on both sides of it, but
// the tangent chain (detail::follow_tangent_chains) stops at the short
// edge, which turns off at an angle, so a dressup of the rim with Tangent
// Chain on ended there on both sides, and the geometry kernel could not end
// the rounding against a face that thin ("cannot end the rounding at a
// vertex", at every radius).
//
// Such a band is no feature of the design: the dressups (Fillet and
// Chamfer) build on the body without it (narrow_faces.hpp: the band taken
// out, its two sides sewn into one edge, its short edges gone), where the
// rim's edges on its two sides meet end to end and the chain runs on round
// the whole outline.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// (The dressups' trace, defined in dressup.cpp: whether MITCAD_DRESSUP_TRACE
// asks for it, and one "dressup-trace:" line. The jogs' search and the
// dressup round them say there why a jog is not taken out, mitcad#5169.)
bool chamfer_trace_on();
void trace_line(const std::string& line);

// An edge across a chain no longer than this (mm), on a face no wider, is
// a jog: a micrometre, a hundred times the closing gaps the drawings leave
// and far below anything a design draws on purpose.
constexpr double kChainJog = 1.0e-3;

// The jogs in the chains of the body's edges: each face no wider than
// kChainJog (band_width) with an edge no longer than kChainJog whose two
// ends each meet one sharp edge along the edge's other face (off the
// band), the two continuing each other's direction across it (within
// kTangentChainAngle), one of them in a chain (`chain`: the set of each
// edge, >= 0, the tangent chains the sets follow added) and the other in
// the same set's chain, or in none where that set runs on along tangent
// chains (`runs_on`, by set: Tangent Chain on). Empty where there is none
// (the body as it is).
ShapeMap chain_jog_faces(const Shape& body, const std::vector<int>& chain, const std::vector<char>& runs_on);

} // namespace mitcad::geometry::detail
