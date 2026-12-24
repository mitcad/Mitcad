// SPDX-License-Identifier: MIT
// Where a Timeline strip cell's or the marker's tooltip goes (mitcad#6004;
// browser/TimelineTipPlace.hpp): right above the cell, a short gap between,
// centered over it and moved in from the screen's edges; below it only where
// the screen has no room above (the strip at the screen's top edge); the
// other way round for a sketch's cell whose steps card opens above it; never
// over the cell, at every icon size and with the strip at the screen's
// bottom edge. The same rule as the request a Wayland compositor gets
// (mitcad#6192), placed here as xdg_positioner says.
#include "UnitTests.hpp"
#include "browser/TimelineTipPlace.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>

#include <QPoint>
#include <QRect>
#include <QSize>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_tip_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::kTimelineTipGap;
using mitcad::timelineTipPlace;
using mitcad::timelineTipRequest;
using mitcad::TimelineTipRequest;

// A screen with a task bar at the bottom.
const QRect kScreen(0, 0, 1920, 1040);

QRect placed(const QSize& tip, const QRect& anchor, bool preferBelow = false) {
  return QRect(timelineTipPlace(tip, anchor, kScreen, kTimelineTipGap, preferBelow), tip);
}

// Where a compositor puts a popup of size `tip` for the request, the window
// at the screen's top-left corner: at the anchor's edge, centered on it; the
// other edge where the first has no room and the other has; then moved in
// from the screen's edges (xdg_positioner's flip_y, slide_x and slide_y).
QRect composed(const QSize& tip, const TimelineTipRequest& request, const QRect& screen) {
  const QRect& anchor = request.anchor;
  const int above = anchor.top() - tip.height();
  const int below = anchor.top() + anchor.height();
  const auto fits = [&](int y) { return y >= screen.top() && y + tip.height() <= screen.top() + screen.height(); };
  int y = request.edge == Qt::TopEdge ? above : below;
  const int other = request.edge == Qt::TopEdge ? below : above;
  if ((request.adjustment & 8U) != 0 && !fits(y) && fits(other)) {
    y = other;
  }
  int x = anchor.left() + anchor.width() / 2 - tip.width() / 2;
  if ((request.adjustment & 1U) != 0) {
    x = std::max(std::min(x, screen.left() + screen.width() - tip.width()), screen.left());
  }
  if ((request.adjustment & 2U) != 0) {
    y = std::max(std::min(y, screen.top() + screen.height() - tip.height()), screen.top());
  }
  return QRect(QPoint(x, y), tip);
}

} // namespace

int timelineTipPlaceTests() {
  failures = 0;
  const QSize tip(260, 48);

  // A cell in the middle of the screen: right above it, centered, the gap
  // between, the cell clear.
  {
    const QRect cell(800, 600, 32, 32);
    const QRect at = placed(tip, cell);
    CHECK(!at.intersects(cell));
    CHECK(at.bottom() + 1 + kTimelineTipGap == cell.top());
    CHECK(at.center().x() == cell.center().x() || at.center().x() == cell.center().x() + 1);
  }

  // Every icon size (cells from 20 to 64 px) with the strip at the screen's
  // bottom edge: above, inside the screen, the cell clear.
  for (int side = 20; side <= 64; side += 4) {
    const QRect cell(900, kScreen.bottom() + 1 - side - 6, side, side);
    const QRect at = placed(tip, cell);
    CHECK(!at.intersects(cell));
    CHECK(at.bottom() < cell.top());
    CHECK(kScreen.contains(at));
  }

  // The strip at the screen's top edge: no room above, so below.
  {
    const QRect cell(400, 10, 32, 32);
    const QRect at = placed(tip, cell);
    CHECK(!at.intersects(cell));
    CHECK(at.top() == cell.bottom() + 1 + kTimelineTipGap);
    CHECK(kScreen.contains(at));
  }

  // The first cell at the screen's left edge and the last at its right
  // edge: moved in, still above and clear.
  {
    const QRect first(2, 900, 32, 32);
    const QRect at = placed(tip, first);
    CHECK(at.left() == kScreen.left());
    CHECK(at.bottom() < first.top());
    const QRect last(kScreen.right() - 33, 900, 32, 32);
    const QRect end = placed(tip, last);
    CHECK(end.right() == kScreen.right());
    CHECK(end.bottom() < last.top());
  }

  // The marker: a narrow slot as high as the strip.
  {
    const QRect marker(1000, 960, 10, 44);
    const QRect at = placed(QSize(420, 24), marker);
    CHECK(!at.intersects(marker));
    CHECK(at.bottom() + 1 + kTimelineTipGap == marker.top());
  }

  // A sketch's cell whose steps card opens above it: below, above only
  // where the screen has no room below (the strip at its bottom edge).
  {
    const QRect cell(800, 600, 32, 32);
    const QRect at = placed(tip, cell, true);
    CHECK(at.top() == cell.bottom() + 1 + kTimelineTipGap);
    const QRect low(800, kScreen.bottom() - 40, 32, 32);
    const QRect up = placed(tip, low, true);
    CHECK(!up.intersects(low));
    CHECK(up.bottom() < low.top());
  }

  // A tooltip taller than the room on either side: the side with more room
  // (here below), inside the screen.
  {
    const QRect cell(800, 300, 32, 32);
    const QRect at = placed(QSize(300, 900), cell);
    CHECK(kScreen.contains(at));
    CHECK(at.bottom() == kScreen.bottom());
  }

  // The request to a Wayland compositor gives the same place, a pixel's
  // rounding of the middle aside: in the middle of the screen, at each edge,
  // and below for a sketch's cell whose steps card opens above it.
  for (const QRect& cell : {QRect(800, 600, 32, 32), QRect(400, 10, 32, 32), QRect(2, 900, 32, 32),
                            QRect(kScreen.right() - 33, 900, 32, 32), QRect(1000, 960, 10, 44),
                            QRect(800, kScreen.bottom() - 40, 32, 32)}) {
    for (const bool preferBelow : {false, true}) {
      const QRect at = composed(tip, timelineTipRequest(cell, 1.0, kTimelineTipGap, preferBelow), kScreen);
      const QRect rule = placed(tip, cell, preferBelow);
      CHECK(at.top() == rule.top());
      CHECK(std::abs(at.left() - rule.left()) <= 1);
      CHECK(!at.intersects(cell));
    }
  }

  // At an Interface size of 125 % and 150 % the request is in the window's
  // native pixels, and the tooltip stays clear of the whole cell there.
  for (const double scale : {1.25, 1.5}) {
    const QRect cell(333, 517, 29, 31);
    const QRect at = composed(tip, timelineTipRequest(cell, scale, kTimelineTipGap), kScreen);
    const double gap = cell.top() * scale - (at.top() + at.height());
    CHECK(gap >= kTimelineTipGap * scale);
    CHECK(gap < kTimelineTipGap * scale + 1.0);
  }
  return failures;
}

MITCAD_UNIT_TEST(timelineTipPlaceTests);
