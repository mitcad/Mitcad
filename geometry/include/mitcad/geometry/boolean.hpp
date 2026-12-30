// SPDX-License-Identifier: MIT
#pragma once

// Boolean operations of a tool with the participant bodies of a feature:
// Join, Cut and Intersect.

#include <cstddef>
#include <optional>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class BooleanOp { Join, Cut, Intersect };

// A solid of the result and the targets (indices into the operation's
// targets) whose material it contains; empty for a piece made of the tool
// alone.
struct BooleanPiece {
  ShapePtr shape;
  std::vector<std::size_t> sources;
};

// `touched[i]`: target i takes part. An untouched target is unchanged and
// has no piece; the caller keeps it as it was. A touched target without a
// piece was removed (a cut through all of it). An Intersect touches a
// target lying wholly inside the tool: its one piece is the target, with its
// names (mitcad#1534).
struct BooleanResult {
  std::vector<BooleanPiece> pieces;
  std::vector<bool> touched;
};

// Join fuses the tool with every target it touches into one or more solids;
// a tool solid that touches no target is a piece of its own. Cut removes the
// tool from each target it overlaps and Intersect keeps the common part; a
// target may split into several pieces. Pieces are in geometric order. Face
// names of the targets and the tool carry through (see naming.hpp).
//
// `within` (mm, 0 for none) widens a Join where it fails exactly
// (mitcad#298), for an importer whose bodies match a file's only within a
// geometric tolerance: a tool that touches no target still joins those
// within `within` of it, and a join whose result is invalid is retried with
// a fuzzy value of up to `within`. Each takes the smallest fuzzy value that
// works; a join that works exactly stays exact. It widens a Cut alike
// (mitcad#235): a cut of a target that fails exactly (an error, an invalid
// result, faces its result's solids could not be built with, pieces of
// the tool left inside the body, or edges left inside its faces where a
// section was lost, mitcad#2094) is retried with the smallest fuzzy value
// up to `within` that gives a valid result of all its faces.
BooleanResult boolean(BooleanOp op, const std::vector<const Shape*>& targets, const Shape& tool,
                      double within = 0.0);

// (mitcad#3815) The join of `tool` with `body` where the two only touch,
// glued: OCCT's gluing of shifted shapes intersects the faces' edges and
// vertices with the other's faces, no section curves of face pairs, so a
// face of the tool that leaves a face of the body tangentially along an
// edge on it (a rounding at a feature's foot) is kept as it is, where the
// exact join works that contact out again only to the kernel's tolerance.
// None unless the result is their union: one valid piece of both, no
// material in common, the volumes added up (within 1e-6). The one piece's
// source is the body (target 0). A pattern built once glues its copies of
// added material onto the body this way. `apart` tells that the caller
// knows by construction that the two hold no material in common (a
// knurl's band in the ring its cut emptied, checked by the cut's volume):
// the search for a ball inside both is left out (mitcad#4861: 1.3-1.5 s
// on a band of 8318 faces); the volumes must still add up.
std::optional<BooleanResult> glued_join(const Shape& body, const Shape& tool, bool apart = false);

// (mitcad#5777) The Join of `tool` with `body` as boolean() makes it, its
// first try made with the fuzzy value `fuzzy` (mm, above 0) and without
// OCCT's face merge after it, for a tool the caller made so that its faces
// lie on the body's only within that value: a solid cut with that fuzzy
// value from solids on the body's own surfaces. The exact join works such
// faces out only to the kernel's tolerance and loses volume there, and
// boolean()'s retry after the loss makes the join again with that fuzzy
// value, where the merge then breaks the result and the join is made a
// third time without it (the valleys' roundings through a tube node,
// node_dressup.hpp: three runs of the kernel's union, 7.4 of the rounding's
// 16.8 s in a bundle check). From there on it is boolean(): the same
// checks of the result and retries, and the faces left on one surface
// joined afterwards.
BooleanResult fuzzy_first_join(const Shape& body, const Shape& tool, double fuzzy);

// (mitcad#7449) `shape` on surfaces and curves of its own: exact copies, the
// same geometry, names, faces and edges in the same order. A piece cut by a
// body has the body's very surface objects on the faces the cut made, and an
// edge holds one curve on a surface, so a later boolean of the two may take
// one's curve for the other's (mitcad#5992). A piece that is to be joined
// with or cut by the body afterwards is cut by such a copy of it. Throws
// where the shape cannot be copied face by face.
ShapePtr own_surfaces(const Shape& shape);

} // namespace mitcad::geometry
