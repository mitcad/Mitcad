// SPDX-License-Identifier: MIT
#pragma once

// Fillets and chamfers with Tangent Chain off whose geometry kernel chain
// runs on past the selected edges (mitcad#2037, mitcad#2193).
//
// OCCT's fillets and chamfers always extend a selected edge along the edges
// that continue it smoothly (a straight edge running into a rounded corner),
// and cannot end a rounding or bevel at such a vertex. With Tangent Chain
// off, only the selected edges are to be dressed. The dressup is built over
// the kernel's whole chain (`full`), and the body is kept as it was over the
// chain's edges no set selects: inside a bounded region round each of them
// (a tube of lofted circles in the planes normal to the edge, ending in those
// planes at its vertices and, at an open chain's ends, twice its radius past
// them), the result is the body's material, outside it the full dressup's.
// Round an arc whose radius is too small for such a tube (it would fold
// over itself on the inside of the bend before it holds the dressup: about
// the dressup's own size or less, as a rounding running into a corner
// rounded with the same radius), the region is instead the sector of a
// cylinder about the arc's axis between the planes normal to the arc at its
// vertices (mitcad#2193). An edge the kernel gives as a B-spline that lies
// on a circle (where an earlier rounding ends on a plane) counts as an arc.
// Each run of unselected edges that follow each other along a chain has a
// region of its own (where a selected edge runs on into rounded corners at
// both its ends, the runs beyond them lie apart). No region reaches back
// across the plane normal to the chain at a selected edge's vertex near
// that vertex: past a corner as tight as the dressup is deep, the tube
// round the next edge would, and put back the body the selected edge's own
// dressup takes away beside it.
//
// Where a selected edge meets an unselected one, the dressup ends in one of
// three ways, tried in this order (ChainEnd):
//
// - Face: against the face that continues the selected edge's face there
//   (the rounded corner). The dressup's cross-section in the plane normal
//   to the edge at the vertex, exactly as the kernel built it, is carried
//   straight on past the vertex and takes away the body's material inside
//   it, within the region kept round the next edges; it ends where it
//   leaves the body through the faces beyond the vertex, in a sharp edge.
//   The edges beyond stay as they are. It applies where those faces turn
//   away from the dressup (the corner of a block, convex chains only):
//   where they turn the other way (a slot's rounded end), the cross-section
//   carried on would cut a groove into the material past the region's
//   bounds, and the face end is not taken.
// - RunOut: the region round that next edge leaves out a tapered region,
//   so that the rounding or bevel runs out over it: in each section normal
//   to the edge, the dressup's cross-section (the bevel's line, the
//   rounding's arc) is moved towards the edge by a depth that grows
//   linearly with the length along the edge, from a little below the full
//   section at the shared vertex to the edge itself just before the edge's
//   far vertex (2 % of its length), where the run-out ends in a point. Not
//   where the next edge is shorter than the dressup is wide, nor over an
//   arc too tight for a tube.
// - Flat: the region ends flat in the plane normal to the edge at the
//   shared vertex, and the dressup ends there with a flat face.
//
// Where the chain runs on round corners tighter than the dressup reaches
// (mitcad#3595), the whole chain is not built first: `full` is the body
// with the selected edges dressed alone (dressed_alone, below), and the
// dressup ends against the faces beyond (Face); the whole chain follows
// where that does not build.
//
// The result is made by OCCT's booleans; the input shapes are not changed.
// The faces keep the dressup's names; the face end's face is
// <feature>:face_end(<edge>) (the selected edge it continues; one face
// with the dressup's where it lies on the same surface), the
// run-out's <feature>:runout(<edge>) (the edge it runs out over), the flat
// end's <feature>:runout_end(<vertex>) (the vertex it ends at).

#include <functional>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The size of a set's rounding or bevel across an edge.
struct RunOutSize {
  bool fillet = false;
  double radius = 0.0;    // a fillet's constant radius; 0 with a chord
  double chord = 0.0;     // a fillet's width across the rounding
  double distance = 0.0;  // a chamfer's distance on the measured face
  double distance2 = 0.0; // two distances: on the other face (0: equal)
  double angle = 0.0;     // distance-angle: radians from the measured face
  int measured = -1;      // the body's measured face (two distances, angle)
};

// A chain (contour) of the geometry kernel that holds selected edges of one
// set without a tangent chain and runs on into edges no set selects.
struct PartialChain {
  std::vector<int> edges;     // the body's edges, in order along the chain
  std::vector<char> selected; // per edge: selected by the set
  bool closed = false;
  int set = -1;
  RunOutSize size;
  // A chamfer's chain of selected edges only that the kernel ends at a
  // vertex where a face beside its end edge narrows to nothing, and where
  // an edge no set selects continues the end edge smoothly (mitcad#4087):
  // that edge is the chain's last (or first), unselected.
  bool vanishing = false;
  // The kernel's chain runs on past the selected edges into edges no set
  // selects (not one of selected edges only that ends where its face
  // vanishes).
  bool runs_on = false;
  // Of a chain that runs on and is also `vanishing` (mitcad#4156: one
  // selected edge of a line and an ellipse running tangentially into each
  // other, the ellipse reaching a vertex where the face beside it
  // vanishes): its first or last edge is the one partial_chains added past
  // that vertex. without_vanishing_ends takes them off again.
  bool added_first = false;
  bool added_last = false;
};

// The chain as the kernel runs it: without the edges partial_chains added
// past the vertices where a face vanishes to a chain that runs on
// (mitcad#4156), no longer `vanishing`. Other chains as they are.
PartialChain without_vanishing_ends(const PartialChain& chain);

// How the dressup ends where a selected edge continues smoothly into an
// unselected one (see above).
enum class ChainEnd { Face, RunOut, Flat };

// The geometry kernel's chains of the selected edges (`owner`: each edge's
// set, -1 for none) that run past the edges of a set with `chain_off` set,
// into edges no set selects; chains that hold edges of several sets are
// left out. `chamfer` takes the chamfer's chains, else the fillet's.
//
// A chamfer's chain of selected edges only also counts where the kernel
// ends it at a vertex at which a face beside the end edge narrows to
// nothing (its two edges there meet tangentially, a cusp) and a sharp edge
// no set selects continues the end edge smoothly, end to end in the same
// direction (the dressups' tangent chain rule, EdgeContinuations), on the
// faces beyond (mitcad#4087: a ramp running up into a top face, its side
// edge an ellipse on a rounded wall that reaches the top tangentially). The
// kernel stops there because the vanishing face is not tangent to the face
// beyond it, and cannot end the bevel there either: no face at that vertex
// crosses it. Such a chain is `vanishing`, that edge its unselected one.
//
// A chamfer's chain that runs on whose first or last edge (selected or
// not) ends at such a vertex is `vanishing` too, the edge continuing it
// there added as its first or last, unselected (`added_first`,
// `added_last`; mitcad#4156: a line selected alone that runs on into an
// ellipse, or the ellipse alone that runs on back into the line, the
// ellipse reaching the vertex where the face beside it vanishes).
std::vector<PartialChain> partial_chains(const Shape& body, const std::vector<int>& owner,
                                         const std::vector<char>& chain_off, bool chamfer);

// The body with the dressup `full` (built over each chain whole, or on its
// isolated selected edges with `selected_alone`) kept over
// the chains' selected edges only, ending as `end` says where a selected
// edge continues smoothly into an unselected one. Null when it cannot be
// built: the regions, tapers or face ends fail, or the result is not one
// valid solid that shows none of their other faces.
ShapePtr over_selected_edges(const std::string& feature, const Shape& body, const Shape& full,
                             const std::vector<PartialChain>& chains, ChainEnd end, bool selected_alone = false);

// With the environment variable MITCAD_DEBUG_RUNOUT set, says on stderr
// where an ending gave up and why (mitcad#2193); else nothing.
void runout_trace(const std::string& what);

// The dressup of the selected edges as the sets ask, at their full size, on
// `piece` (a part of the body): `edges` lists each selected edge by its
// name on the piece with the index of its set.
using DressPiece =
    std::function<ShapePtr(const Shape& piece, const std::vector<std::pair<int, std::string>>& edges)>;

// The chains' selected edges dressed alone, for the face end where the
// dressup over the kernel's whole chain cannot be built (mitcad#3595: a
// bevel 16 wide along a straight edge whose chain runs on round corners
// rounded with 3, where no bevel of that width fits). The body is cut in
// the planes normal to the chains at the vertices where a selected edge
// meets an unselected one; `dress` dresses the part of it between those
// planes that holds the selected edges, where the kernel's chains end at
// the planes, and that part is joined to the rest of the body again. The
// result is the body with the dressup over the selected edges only, ending
// flat in those planes, the faces there named <feature>:runout_tool; the
// face end (over_selected_edges with ChainEnd::Face) carries it on past
// the vertices and takes those faces away. It applies only where a corner
// of a chain past its selected edges bends more tightly than the dressup
// reaches and no selected edge does, which it checks by geometry before
// any boolean or kernel call (a dressup whose whole chain fails for other
// reasons pays nothing for it). Null where it does not apply or cannot be
// built: a concave chain, no such corner, a plane that cuts a selected edge, the
// selected edges not in one part, the dressup of the part failing, or the
// parts not joining into one solid. The input is not changed.
//
// A `vanishing` chain (mitcad#4087) needs no tighter corner: past its
// vertex the bevel has run onto the face beyond the vanishing face, and the
// kernel can end it only against the plane there.
ShapePtr dressed_alone(const std::string& feature, const Shape& body, const std::vector<PartialChain>& chains,
                       const DressPiece& dress);

// The flat end of dressed_alone's result `flat` where every chain is
// `vanishing` (mitcad#4087; also a fillet's variable radius above zero at both
// ends, whose chains are marked so to end flat where they run on, mitcad#8064): the bevel ends in the plane normal to the
// chain at the vertex where its face vanishes, the face it leaves there in
// that plane named <feature>:runout_end(<vertex>) as the flat end's
// (ChainEnd::Flat). No face end: past that vertex the faces beyond carry
// the bevel's own cross-section on (the next edge's bevel), so carrying it
// on would bevel the edge not selected. Null where a face of the planes is
// left anywhere but at such a vertex, or the result is not one valid solid.
ShapePtr ended_flat(const std::string& feature, const Shape& body, const Shape& flat,
                    const std::vector<PartialChain>& chains);

// The rounding of the selected edges on `part` (a part of the body), as
// their sets ask, at their full size: `edges` lists each selected edge's
// set, its name on the part and its name in the body.
using DressPart = std::function<ShapePtr(const Shape& part,
                                         const std::vector<std::tuple<int, std::string, std::string>>& edges)>;

// A rolling-ball rounding of straight edges between two planes whose chain
// ends at a vertex against a plane face that the rounding's section reaches
// only past where a face beside the edge has ended (GitHub #1216, mitcad#3595:
// the 6 mm rounding of a cap's edge along a side, after a bevel 16 by 8
// across the cap's other end: the rounding's contact on the side meets the
// bevel 13 mm past the edge's end, the side ends 5 mm past it, where a
// corner rounded with 3 begins, so the kernel cannot end it on the bevel). Along a straight edge
// between planes the rounding is its section swept straight; it ends where
// that sweep leaves the body. The body is cut in the plane normal to the
// edge a little before the section first meets the end face; `dress`
// rounds the part before that plane (the kernel's rounding of the edge,
// ending flat there), the part is joined to the rest of the body again,
// and the section, exactly as the kernel built it, is carried straight on
// past the plane: the material inside it that joins the section is taken
// away, so that the rounding ends on the end face and wherever else it
// leaves the body. `radius_of` gives each selected edge's constant radius
// (0: not such a rounding). Checked by geometry before any boolean or
// kernel call: one or two selected edges, each with such an end, where the
// end face slants across the section (one contact meets it at the vertex or
// before, the other only past where its face has ended); fillet() tries it
// only in its outermost call, after every other way failed. Null where it
// does not apply (more edges, an edge that is not straight, faces beside it
// that are not planes, a concave edge, no such end) or the result is not
// one valid closed solid. The input is not changed.
ShapePtr rounded_past_end_faces(const std::string& feature, const Shape& body, const std::vector<int>& owner,
                                const std::function<double(int)>& radius_of, const DressPart& dress);

} // namespace mitcad::geometry::detail
