// SPDX-License-Identifier: MIT
#pragma once

// How a new feature's tool lies against bodies, for the operation a new
// Extrude chooses until the user picks one (mitcad#289): Join where the
// tool touches a body, Cut where it goes into one, New Body otherwise.

#include <vector>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class ToolContact {
  Apart,   // farther from the body than the joins' contact distance
  Touches, // touching or overlapping it, its inside outside the body
  Inside,  // the inside of a solid of the tool is inside the body
};

// The contact of the tool with each body, cheap enough to follow a dragged
// distance: a body whose box the tool's box does not reach is apart without
// more; the others get the test Join uses (detail::shapes_touch), and a
// body the tool touches is classified at a point inside each solid of the
// tool (its middle, or just inside a face where the middle is not in it).
std::vector<ToolContact> tool_contacts(const Shape& tool, const std::vector<const Shape*>& bodies);

// Whether two bodies come within `distance` (mm) of each other, one inside
// the other counting (mitcad#6061): the answer their exact distance gives,
// by the test Join uses. Only the faces of each whose boxes reach the
// other's are measured, and none farther than the distance; the exact
// distance of a small body to one of thousands of faces measures every
// pair that may be nearer than the nearest found so far.
bool touch_within(const Shape& a, const Shape& b, double distance);

namespace detail {

// Whether the shapes touch or overlap within the joins' contact distance
// (a solid inside the other counts): the test Join uses (boolean.cpp).
bool shapes_touch(const Shape& a, const Shape& b);
// The same within a distance of the caller's (mm) instead.
bool shapes_touch_within(const Shape& a, const Shape& b, double distance);

// Whether the shapes are shown to hold material in common, more than the
// billionth of the target's box: a ball found inside both from points of
// one's faces inside the other (boolean.cpp's overlaps, mitcad#2860; its
// points where the other's box is, mitcad#4589). True proves it; false
// only says that no point tried showed it. Shapes that only touch do not.
bool shapes_overlap(const Shape& target, const Shape& tool);
// The check of a join's pieces as a union (boolean.cpp's whole_join,
// mitcad#8094), for its tests: `joined` as it is where its pieces are the union
// of the targets it touched and the tool, else that union made again; it
// throws where that fails too.
BooleanResult checked_join(BooleanResult joined, const std::vector<const Shape*>& targets, const Shape& tool,
                           double within);

} // namespace detail

} // namespace mitcad::geometry
