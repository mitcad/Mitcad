// SPDX-License-Identifier: MIT
#pragma once

// The names a shape's faces, edges and vertices had before a join merged
// faces of its bodies into one (Shape::former_names, mitcad#8151, W-768): made
// where the merge is, and carried through later operations. Internal to the
// geometry library.

#include <memory>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The names of `before`, the solids as an operation made them, each a Shape of
// its own (measured on a copy, as the merge writes into the edges it shares),
// for `after`, a solid of the result once its faces were merged. Only what a
// name with a merged face, or with another piece of the same face, can mean.
// Null where no face of `after` was made of several of `before`. `tell` prints
// the vertices at merged faces on standard error.
//
// A face lies in the one that has all its names and, of several pieces of
// that name, holds a point inside it; an edge in the one with its ends and
// its middle, or in the longer one it lies on. What is made of several counts
// only where their areas or lengths add up to its own: else they are gone.
std::shared_ptr<const Shape::FormerNames> names_before_merge(const std::vector<ShapePtr>& before, const Shape& after,
                                                             bool tell = false);

// `former`, names of `from`, for `to`, which an operation made of it. A face,
// edge or vertex goes on where `to` has one in its place between the same
// faces (by their names without piece numbers); it is gone otherwise. With
// `count` it is gone too where the number of edges or vertices between those
// faces changed: a name could then mean another. Null when nothing is left.
std::shared_ptr<const Shape::FormerNames> names_carried(const Shape::FormerNames& former, const Shape& from,
                                                        const Shape& to, bool count);

} // namespace mitcad::geometry::detail
