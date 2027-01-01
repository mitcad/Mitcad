// SPDX-License-Identifier: MIT
#pragma once

// Moved, mirrored and scaled copies of shapes, for moves, patterns,
// mirrors, alignments and scales. (The geometry that names resolve to is
// datum.hpp's.)

#include <array>
#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// An affine map p' = linear * p + translation; `linear` is row-major.
struct Affine {
  std::array<std::array<double, 3>, 3> linear{{{1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  std::array<double, 3> translation{0, 0, 0};
};

// A copy of the shape mapped by `map`. Rigid motions, mirrors and uniform
// scales keep the surface types; a non-uniform scale turns the faces into
// B-splines (planes stay flat). Face names stay; with `rename` (e.g.
// "F9:inst2") every face name n becomes "<rename>(n)". Throws for a
// degenerate map.
ShapePtr transform_shape(const Shape& shape, const Affine& map, const std::string& rename = {});

// The shape moved by `map` for a Move (mitcad#838). A rotation and a
// translation move it as a location on the same B-rep: its faces, their
// surfaces and the triangulations they have are the input's, so a moved
// body is drawn from the meshes it has, none made again. The input is not
// changed (the result shares its sub-shapes, as results share their
// unchanged parts with inputs). A mirror or a scale, and a body with faces
// without surfaces (a mesh body), are moved as transform_shape moves them.
// Face names and errors as transform_shape's.
ShapePtr move_shape(const Shape& shape, const Affine& map, const std::string& rename = {});

// transform_shape of each shape by its map (`maps` as many as `shapes`),
// without renaming, in their order: made beside each other on OCCT's
// threads, each as it is made alone (mitcad#2021: a drawing view placed
// 884 bodies one after another for 3 s). The first failure in the order of
// the shapes is thrown as transform_shape throws it.
std::vector<ShapePtr> transform_shapes(const std::vector<ShapePtr>& shapes, const std::vector<Affine>& maps);

struct BoundingBox; // (query.hpp)

// bounding_box (query.hpp) of the shape placed by `placement`, along the
// axes it is placed in: the tight box of its trimmed faces there. A rigid
// placement makes no named copy (naming the edges of a turned one measures
// them), and the box of each rotation is kept with the shape, whatever the
// translation (mitcad#8051: Physical Properties of an assembly moved and
// boxed every turned body anew each time). Any other map boxes a moved copy.
BoundingBox placed_bounding_box(const Shape& shape, const Affine& placement);

} // namespace mitcad::geometry
