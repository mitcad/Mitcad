// SPDX-License-Identifier: MIT
#pragma once

// Material standing free on a face beside a concave edge that a fillet or
// chamfer fills (W-549): a pin or boss on the plate beside a post's foot, or
// on the post's wall over it, that is joined to the body only by its own
// foot, an inner loop of that face. A dressup of concave edges adds material
// only, so all of what stands there is in the right result: what the dressup
// covers lies inside it, the rest stands out of it.
//
// The geometry kernel does not see such a pin where its foot lies wholly
// between the edge and the dressup's contact: no contact line meets it. Its
// foot goes with the part of the face that the dressup covers, and all its
// faces with it. A pin of radius 0.5, 1 high, 0.9 from the wall of a post
// chamfered by 1.5 at its foot was gone, 0.318 mm3 of it above the bevel, and
// the solid was valid. A pin that reaches past the contact was not built.
//
// The exact result needs no such search in the kernel: the body with the
// material taken off its face is dressed, and the material joined to it again
// whole (cut_out_again, cutouts.hpp).

#include <optional>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "cutouts.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Material standing on `face`, `wall` the first of its faces found there,
// `clear` from the dressed `edge` nearest it (each by index in the body).
struct StandingMaterial {
  int edge = -1;
  int face = -1;
  int wall = -1;
  double clear = 0.0;
  // The material past the face, a copy.
  TopoDS_Shape solid;
  // Its faces, and its loops on `face`, where it can be taken off there (it
  // meets the rest of the body nowhere else, and the face closed under it lies
  // in the body all over). Else empty: a boss with a bore on down into the
  // plate, or a bridge from the plate to the post.
  std::vector<int> walls;
  std::vector<TopoDS_Shape> loops;
};

// What stands so within `contact` (how far the dressup reaches along its faces
// at most) of the concave edges among those that `owner` dresses (a set per
// edge, -1 for none).
std::vector<StandingMaterial> standing_material(const Shape& body, const std::vector<int>& owner, double contact);

// Whether `result`, a dressup of the body, holds all of it.
bool holds_standing(const Shape& result, const std::vector<StandingMaterial>& standing);

// The body with it taken off its faces, for cut_out_again. None where a piece
// cannot be taken off, or a dressed edge would go with it.
std::optional<Cutouts> without_standing(const Shape& body, const std::vector<int>& owner,
                                        const std::vector<StandingMaterial>& standing);

// Material standing in the corner along a dressed concave edge, on both its
// faces (W-550): a pin on the plate that runs into a post's wall, a rib's stump.
// It parts the post's foot, and the dressup of the two ends has to go on over it
// or end on it and begin again behind it. The geometry kernel joins the ends
// where exact pieces reach both of them (port patches 7963 and 8483); it built
// nothing with the post's seam a hair beside the pin's corner, with a wider pin
// on the foot's other side, or with a pin just as high as the contact. As above,
// what stands there is all in the right result, so the body without it is
// dressed, its two faces grown together under it, and the material joined again.
//
// Whether something stands so between exactly two ends of dressed edges of the
// same two faces, told by the edges and faces alone. Not where a dressed edge is
// not concave (its dressup takes material away, also from under what stands
// there), nor where an edge between those faces is not dressed by the same set
// (the dressup ends there).
bool parts_dressed_edges(const Shape& body, const std::vector<int>& owner);

// The body without it, its other faces grown together as OCCT's defeaturing grows
// them, for cut_out_again. None where it cannot be taken off so that the two
// make up the body exactly.
std::optional<Cutouts> without_parting(const Shape& body, const std::vector<int>& owner);

} // namespace mitcad::geometry::detail
