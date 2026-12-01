// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QPoint>
#include <QRect>

namespace mitcad {

// The orientation cube beside a top row's contents (mitcad#2872, GitHub
// mitcad/Mitcad#916): where the Floating layout puts the cube's corner when
// the lowest top row (the toolbar panel) leaves a corner free at its lower
// right (below its tab row, right of its groups).
//
// `row` is the row's place, `freeCorner` the corner its contents leave free
// (to the row's right and bottom edges; empty: none), both in the layout's
// coordinates; the cube's square is `size` wide and high with its left
// edge at `cubeLeft` (its right edge where the cube's corner ends: the
// view's, or left of a panel on the right edge). It nests when the whole
// square is at least `gap` right of the free corner's left edge, its top
// `gap` below the free corner's top, and it then starts above `below`
// (where it would start below the rows); else there is no nest and the
// cube stays below the rows.
struct CubeNest {
  int top = 0;  // the square's top
  QRect cutout; // the part of the row the cube keeps free: from `gap` left of the square to the row's lower right
};

inline std::optional<CubeNest> nestCube(const QRect& row, const QRect& freeCorner, int cubeLeft, int size,
                                         int below, int gap) {
  if (row.isEmpty() || freeCorner.isEmpty() || size <= 0) {
    return std::nullopt;
  }
  const QRect corner = freeCorner & row;
  if (corner.isEmpty() || cubeLeft - gap < corner.left() || cubeLeft - gap > row.right()) {
    return std::nullopt;
  }
  const int top = corner.top() + gap;
  if (top >= below) {
    return std::nullopt;
  }
  CubeNest nest;
  nest.top = top;
  nest.cutout = QRect(QPoint(cubeLeft - gap, corner.top()), row.bottomRight());
  return nest;
}

} // namespace mitcad
