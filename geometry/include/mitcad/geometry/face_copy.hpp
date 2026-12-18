// SPDX-License-Identifier: MIT
#pragma once

// The faces a run of features made, as solids to copy: a pattern's
// "optimized" compute option copies the result faces of the features it
// repeats instead of working the features out again at each element.
//
// What features did to a body is what lies between the body before them
// and the body after them: the material they added (a boss with the
// roundings at its foot and on its top) and the material they removed (a
// pocket with its chamfer). Each piece is a closed solid whose faces are
// the result faces the features made, with the faces of the body they
// stood on as its seam; copied to an element and joined to (or cut from)
// the body there it gives the body the features' faces give, without a
// rounding or chamfer worked out again on the copy.
//
// A copy of added material stands on the body only where its seam lies
// on the body's faces: where the faces of the body under the seam end (a
// groove beside the boss, the edge of a plate) the material over that
// part has nothing to stand on and is left out (supported_copies).

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// Material that `after` has and `before` lacks: the solid and its seam, the
// planar faces of the solid that lie on faces of `before` (a compound of
// those faces, as the solid has them; null when there are none).
struct AddedMaterial {
  ShapePtr solid;
  ShapePtr seam;
};

struct FeatureChanges {
  // after minus before, to join to a copy's body.
  std::vector<AddedMaterial> added;
  // before minus after: the material `after` lacks, to cut from it.
  std::vector<ShapePtr> removed;
};

// The material `after` has and `before` lacks and the material `before`
// has and `after` lacks, as closed solids (a body of one operation's
// results next to the body it came from: their unchanged faces coincide).
// The boolean runs only around the faces where the two differ
// (removed.hpp), so that a large body costs what the features' own
// neighbourhood does. Both empty when the bodies do not differ. Face names
// carry through from both bodies. Slivers along faces the two share are
// left out. Added material is made of `after`'s own faces where it can be
// (mitcad#3815): each connected set of the faces the features made, closed
// by a face over the hole they left in a face of the body (on that face's
// surface, bounded by the features' own edges), kept where those solids
// are the boolean's pieces to its noise. A rounding at a feature's foot
// that leaves the body's face tangentially then keeps its exact area,
// which the boolean finds only to the kernel's tolerance. Sets whose edges
// with the body are not whole holes of the body's faces keep the
// boolean's pieces. A face of either body that the pieces hold in several
// pieces, one in each of several solids, is named in each as the body's
// face is (not numbered over the pieces as the cut numbers them,
// mitcad#5153), so that the copies of its pieces carry one name.
FeatureChanges feature_changes(const Shape& before, const Shape& after);

// The part of each copy of added material that stands on `body`: `solids[i]`
// with its `seams[i]` (null: none) moved to the same place. The material
// over a part of a planar seam face that no planar face of the body lies
// under (coplanar, facing it) is cut off, along the seam's normal; a copy
// whose seam lies wholly on the body's faces is as it is, one with nothing
// under it is null. Copies without a seam are as they are.
std::vector<ShapePtr> supported_copies(const Shape& body, const std::vector<ShapePtr>& solids,
                                       const std::vector<ShapePtr>& seams);

// (mitcad#5153) `body`, after the copies `tools` (the removed material's
// copies cut from it, the added material's joined to it) were applied, with
// the pieces of one face of the copies joined into one face again. A face
// the features made can lie partly in the material they added and partly in
// the material they removed (a rounding at a wall's foot that runs over a
// face of the body before it: the part outside that face bounds the added
// material, the part inside it the removed): feature_changes then gives a
// piece of it to each solid, and the cut and the join bring the two pieces
// back as two faces, on copies of one surface, which the booleans' join of
// faces leaves apart where the surface is a rational B-spline (a rounding's)
// (same_surface). Only such pieces are joined: faces of `body` on B-spline
// surfaces named N or as pieces of it ("N#0", "N#1"), where N is a name
// that more than one face of the tools holds (feature_changes names each
// piece as the face it is a piece of), that meet along an edge on one
// surface (detail::join_surface_pieces, rational surfaces too); the joined
// face is named N, as the face the features made. Null when there is
// nothing to join, or the joined faces would not be valid (the pieces then
// stay as they are).
ShapePtr join_copied_pieces(const Shape& body, const std::vector<ShapePtr>& tools);

} // namespace mitcad::geometry
