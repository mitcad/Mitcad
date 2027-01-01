// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QPoint>
#include <QRect>

namespace mitcad {

// The orientation cube in a top row's upper right corner (mitcad#2872,
// GitHub mitcad/Mitcad#916; mitcad#3093): where the Floating layout puts
// the cube's corner (the cube with its house and arrows) when Preferences ›
// Display › Compact view is on (`compact`, CompactView.hpp) and the lowest
// top row (the toolbar panel) leaves its upper right corner free: its tab
// row with the command search moved left, and its groups, end left of the
// cube. Off (the default), the cube always stays below the rows, at every
// window size, as before mitcad#2872.
//
// `row` is the row's place, `freeCorner` the corner its contents leave free
// from the row's top (right of the tab row's contents at their least width,
// the search moved left, and of the groups; to the row's right and bottom
// edges; empty: none), both in the layout's coordinates; the cube's square
// is `size` wide and high with its left edge at `cubeLeft` (its right edge
// where the cube's corner ends: the view's, or left of a panel on the right
// edge). It nests when the whole square is at least `gap` right of the free
// corner's left edge; its top is then the free corner's top (the row's
// upper edge), which must be above `below` (where it would start below the
// rows); else there is no nest and the cube stays below the rows.
struct CubeNest {
  int top = 0;  // the square's top
  QRect cutout; // the part of the row the cube keeps free: from `gap` left of the square to the row's lower right
};

inline std::optional<CubeNest> nestCube(bool compact, const QRect& row, const QRect& freeCorner, int cubeLeft,
                                         int size, int below, int gap) {
  if (!compact || row.isEmpty() || freeCorner.isEmpty() || size <= 0) {
    return std::nullopt;
  }
  const QRect corner = freeCorner & row;
  if (corner.isEmpty() || cubeLeft - gap < corner.left() || cubeLeft - gap > row.right()) {
    return std::nullopt;
  }
  const int top = corner.top();
  if (top >= below) {
    return std::nullopt;
  }
  CubeNest nest;
  nest.top = top;
  nest.cutout = QRect(QPoint(cubeLeft - gap, corner.top()), row.bottomRight());
  return nest;
}

// The toolbar panel's tab row beside a cut-out (mitcad#3093): how far its
// contents move left of their place at the row's right end, so that the
// command search ends at its own margin left of the cut-out. `rowRight` is
// one past the tab row's right edge and `cutoutLeft` the cut-out's left
// edge, in the same coordinates; 0 without a cut-out (an empty one) or one
// right of the row.
inline int tabRowShift(int rowRight, const QRect& cutout) {
  if (cutout.isEmpty()) {
    return 0;
  }
  return rowRight > cutout.left() ? rowRight - cutout.left() : 0;
}

// The free corner's left edge from the toolbar panel's contents
// (mitcad#3093): right of the tab row's contents at their least width
// (`tabRowEnd`: the row's left edge plus its contents' width with its
// margins at their usual size, the search moved left beside the tabs) and
// of the groups (`groupsEnd`, with their row's margin), whichever ends
// further right.
inline int freeCornerLeft(int tabRowEnd, int groupsEnd) { return tabRowEnd > groupsEnd ? tabRowEnd : groupsEnd; }

// An upper right card (the Command card, the selection details) under a
// cube that is not nested (Compact view off, or no room; mitcad#2872, the
// second round of GitHub
// mitcad/Mitcad#916: a tall card moved up to the rows and pushed the cube
// left of it, toward the view's middle): the card starts below the cube's
// corner and scrolls, so that the cube stays at the view's upper right,
// while that leaves it at least half the room it would have from the rows
// down. `roomBelow` is the card's room below the cube, `roomFromRows` the
// room it would have from the rows down (both within its share of the
// view). In a window too short for that, the card moves up to the rows and
// the cube left of it (mitcad#655), clear of each other either way.
inline bool cardBelowCube(int roomBelow, int roomFromRows) {
  return roomFromRows <= 0 || 2 * roomBelow >= roomFromRows;
}

// Whether such a card stands beside the cube, up at the rows, rather than below
// it (mitcad#8158, GitHub mitcad/Mitcad#2162): it does when `wanted`, its height
// with all its content, has no room below the cube and cardBelowCube leaves it
// too little there. A card that stands there already (`beside`) goes back only
// once it fits below with a quarter of that room to spare: a line that a preview
// or the pointer adds or takes away moves it neither way.
inline bool cardBesideCube(int wanted, int roomBelow, int roomFromRows, bool beside) {
  if (cardBelowCube(roomBelow, roomFromRows)) {
    return false;
  }
  return wanted > (beside ? roomBelow - roomBelow / 4 : roomBelow);
}

} // namespace mitcad
