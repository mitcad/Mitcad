// SPDX-License-Identifier: MIT
#pragma once

// Lofts with end conditions or rails (see loft.hpp). The sections are made
// compatible edge for edge; each side face is a surface whose rows
// interpolate the sections' poles together with the derivatives the end
// conditions ask for, then bent through the rails; the faces are sewn with
// the caps into a solid. Internal to the geometry library.

#include <cstddef>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>

#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// A section to skin: its outer wire, or a vertex; or an open wire, a
// chain of curves (mitcad#2345: no corners at its ends, no rails, no caps).
struct SkinSection {
  TopoDS_Shape shape;
  bool point = false;
  std::optional<gp_Dir> normal; // the plane of a sketch region or of a chain
  ShapePtr body;                // a face of a body: the body and the face
  TopoDS_Face face;
  // Tangent Edges: Merge (mitcad#2162): each joined edge of `shape` with
  // the section's own edges it joins (a face's: tangent and smooth ends
  // follow the faces next to those).
  std::vector<std::pair<TopoDS_Edge, std::vector<TopoDS_Edge>>> sources;
  // A Perpendicular end's face (mitcad#2345), found on its body; null: the
  // section's own face, or its plane (`normal`). At a chain a Tangent end's
  // face too (mitcad#4438), the face it continues across its edges.
  TopoDS_Face end_face;
  // Keep Opening (mitcad#5928), set alike on every section of the loft: a
  // Tangent end's takeoff at each point of the section as long as the
  // point is from its corresponding point on the next section (times the
  // weight), not the mean distance between corresponding vertices, and the
  // far end's rule measured so too; a side face whose two sections run
  // along one edge (every row of its poles across the loft at one point)
  // is left out, the caps sewn along that edge. Two faces turned about an
  // edge they share then loft into the same shape scaled from the edge at
  // every place along the loft, an opening inside the outer walls all the
  // way.
  bool walls = false;
};

// The solid through the sections (two or more, points only first or last),
// side faces named after the edges of `named` (one of the sections), caps
// `first` and `last` (empty for none). Names are not numbered yet. `closed`:
// from the last section back to the first, periodic and tangent-continuous,
// without caps; `solid` false: the side faces only, a shell. Without end
// conditions and rails the surfaces are the piecewise cubic Hermite ones
// (HermiteInterpolation).
//
// `seams_only` (mitcad#2141, mitcad#2143): two sections with free ends and
// no rails, the faces ruled across matched edges as OCCT's through-sections
// rules them, but tangent all along every line between matched vertices
// through which both sections run on smoothly, the faces of a chain joined
// so pieces of one surface continuous in its first derivative (periodic
// round the whole section; match_seams in loft_skin.cpp); null when no
// such line needs it, or for other lofts.
//
// `matched`: every section that is not a point is one edge starting at the
// point matching its neighbour's, running the same way round (merged
// tangent edges, mitcad#2162): lofted as they are, without OCCT's matching
// of the sections.
//
// A side that is one surface all round the sections (one closed edge per
// section, or a chain of `seams_only` round the whole section) is made
// periodic where it closes smoothly, as the kernel's offset takes a
// closed surface (mitcad#2141, mitcad#2271).
//
// `reverse_pairing` (mitcad#4438, Reverse Edge Pairing): open sections
// without rails, once matched, have every section after the first that is
// not a point turned round (its curves in reverse order, each reversed), so
// that the first two meet at their other ends; with rails, or closed
// sections, nothing changes.
//
// `extra` (mitcad#4669, loft.hpp's matches and perpendicular_at): matching
// points, one per section in each match, at which the sections are split
// and matched as rails match them (without bending towards them), open
// sections by the points' order along them (mitcad#6198); `numbers` the
// matches' numbers in the refusals (empty: 1, 2, ...); and per section the
// normal of the plane an inner section is crossed at right angles to (none:
// free there). Along rails (mitcad#6198) every rail must cross such a
// section along that normal, as the loft then does.
struct SkinExtra {
  std::vector<std::vector<gp_Pnt>> matches;
  std::vector<std::size_t> numbers;
  std::vector<std::optional<gp_Dir>> crossing;
  // (mitcad#7369) The matches are the sections' corners (loft_corners.hpp),
  // not points a person gave: where an edge is cut between them, every
  // piece runs by arc length, so that two sides beside a cut that all the
  // sections run through smoothly are tangent along it.
  bool by_length = false;
};

ShapePtr skinned_loft(const std::vector<SkinSection>& sections, const LoftEnd& start, const LoftEnd& end,
                      const std::vector<Path>& rails, const NamedWire& named, const NameList& first,
                      const NameList& last, bool closed = false, bool solid = true, bool seams_only = false,
                      bool matched = false, bool reverse_pairing = false, const SkinExtra& extra = SkinExtra());

// (mitcad#6198) The sections matched at `extra.matches` for a loft that is
// not skinned (a ruled one through more than two sections, or closed): each
// section's wire of the matched edges, as many on every section, from
// corresponding vertices and run the same way (a point section as it is),
// and the first of them that is not a point with the names of `named`, the
// edges' own before they were split.
struct PointMatched {
  std::vector<TopoDS_Shape> sections;
  NamedWire named;
};

PointMatched matched_at_points(const std::vector<SkinSection>& sections, const NamedWire& named,
                               const SkinExtra& extra, bool solid);

// (mitcad#2271) Each face of the loft (built just now, owned by the
// caller) on a B-spline surface that closes on itself round the sections,
// smoothly, put on that surface made periodic (as skinned_loft makes its
// sides), its edges' curves on it carried over: the same points within
// 1e-6 mm, the same faces, edges and names. OCCT's through-sections closes
// such a side as a clamped surface, which the kernel's offset does not take
// outward. True when a face changed.
bool periodic_closed_sides(const TopoDS_Shape& loft);

// --- For the pairing of sections at their corners (loft_corners.hpp,
// mitcad#7369)

// Per section, whether it is run the other way round when closed sections
// are matched at points, so that each goes round as the one before it (a
// point section and the first one never are).
std::vector<bool> turned_sections(const std::vector<SkinSection>& sections);

// Whether OCCT's matching gives the sections as many edges each.
bool kernel_matches(const std::vector<SkinSection>& sections);

// The i-th of `count` sections in words: "the first profile", "the last
// profile" (of three or more), "profile 12".
std::string section_words(std::size_t i, std::size_t count, const std::string& noun);

} // namespace mitcad::geometry::detail
