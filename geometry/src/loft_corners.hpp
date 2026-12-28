// SPDX-License-Identifier: MIT
#pragma once

// Which point of a loft's closed section meets which point of the next,
// where OCCT's matching cannot tell (mitcad#7369, GitHub mitcad/Mitcad#2037:
// thin curved strips on three tilted planes). OCCT's matching of sections
// with different numbers of edges (BRepFill_CompatibleWires, its polar
// method) sends a ray from each section's centre through its vertices onto
// the next section. The centre of a thin arc strip lies beside the strip:
// such a ray meets the strip twice or not at all, a vertex is left without
// a partner (the lookup of its partner failed inside the kernel, or the
// sections came out with different numbers of edges), or meets a point of
// the wrong rim and cuts the sides there. With equal numbers of edges it
// compares the vertices' distances alone and may turn a section round,
// which on a thin strip exchanges its two rims for next to nothing.
//
// Such sections are matched at their corners here. Internal to the geometry
// library.

#include <string>
#include <vector>

#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>

#include "loft_skin.hpp"

namespace mitcad::geometry::detail {

// How the sections meet; both empty: as OCCT matches them.
struct SectionPairing {
  // The sections' wires of their own edges (a point section's null), each
  // running the same way round as the one before it and starting at the
  // corner that meets that one's start: they loft edge for edge as they are.
  std::vector<TopoDS_Wire> wires;
  // Corners that meet, a point per section each (a point section's own), in
  // their order round the first section: matching points (LoftSpec::matches).
  std::vector<std::vector<gp_Pnt>> corners;
};

// The pairing of a loft's sections without rails, matching points or a
// centre line. Closed sections are paired at their corners where the centre
// of one of them lies outside it, or where OCCT's matching of them fails:
//
// - as many edges each, planar, with their corners at the same places round
//   them: `wires`;
// - otherwise `corners`: the section with the fewest corners has all of its
//   corners matched, each other section as many of its own, in order round
//   it, chosen so that, each section laid on its neighbour (its plane turned
//   onto that one's, centre on centre, both by their lengths round), the
//   corners lie nearest and turn alike. A corner left over is a vertex of
//   the matched sections too, as far along on the others.
//
// A corner is a vertex where the section turns by more than one degree. Open
// sections, and others OCCT matches, are left to it. Refused in words, naming
// two sections by their places (`noun`: "profile" or "section"), where OCCT's
// matching fails and a section has no corner to match.
SectionPairing pair_at_corners(const std::vector<SkinSection>& sections, const std::string& noun);

} // namespace mitcad::geometry::detail
