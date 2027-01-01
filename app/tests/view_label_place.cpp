// SPDX-License-Identifier: MIT
// Where the Simulate workspace's cards over the 3D view go
// (view/ViewLabelPlace.hpp, mitcad#6074): a label beyond its arrow's end, on
// another side where it would cover a label or the legend or leave the view,
// and the legend right of the Browser's rows and above the navigation bar.
#include "UnitTests.hpp"
#include "view/ViewLabelPlace.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QSizeF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_label_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::labelBox;
using mitcad::LabelSide;
using mitcad::LabelSpot;
using mitcad::lowerLeftPlace;
using mitcad::nearestPlace;
using mitcad::placeLabels;

const QRectF kArea(0.0, 0.0, 1000.0, 600.0);
const QSizeF kSize(80.0, 20.0);

LabelSpot spot(double x, double y, double alongX = 0.0, double alongY = 0.0) {
  LabelSpot made;
  made.at = QPointF(x, y);
  made.along = QPointF(alongX, alongY);
  made.size = kSize;
  return made;
}

void sideTests() {
  // Without an arrow to the right; with one beyond its end.
  const std::vector<LabelSide> sides =
      placeLabels({spot(200.0, 100.0), spot(200.0, 200.0, -60.0, 20.0), spot(200.0, 300.0, 5.0, -60.0),
                   spot(200.0, 400.0, 5.0, 60.0), spot(500.0, 400.0, 60.0, 0.0)},
                  kArea, {});
  CHECK(sides == std::vector<LabelSide>({LabelSide::Right, LabelSide::Left, LabelSide::Above, LabelSide::Below,
                                         LabelSide::Right}));
  // A label never lies on its point.
  for (const LabelSide side : {LabelSide::Right, LabelSide::Left, LabelSide::Above, LabelSide::Below,
                               LabelSide::FarAbove, LabelSide::FarBelow}) {
    const QRectF box = labelBox(QPointF(200.0, 100.0), kSize, side);
    CHECK(box.size() == kSize && !box.contains(QPointF(200.0, 100.0)));
  }
}

void crowdedTests() {
  // Two points close together: the second label takes the other side.
  const std::vector<LabelSide> close = placeLabels({spot(200.0, 100.0), spot(204.0, 104.0)}, kArea, {});
  CHECK(close == std::vector<LabelSide>({LabelSide::Right, LabelSide::Left}));
  // Four at one point, higher than the gaps over and under it: the labels at
  // its sides reach there, so the others go past them.
  std::vector<LabelSpot> crowd(4, spot(200.0, 100.0));
  for (LabelSpot& one : crowd) {
    one.size = QSizeF(80.0, 24.0);
  }
  const std::vector<LabelSide> apart = placeLabels(crowd, kArea, {});
  CHECK(apart == std::vector<LabelSide>({LabelSide::Right, LabelSide::Left, LabelSide::FarAbove,
                                         LabelSide::FarBelow}));
  for (std::size_t i = 0; i < apart.size(); ++i) {
    for (std::size_t k = i + 1; k < apart.size(); ++k) {
      CHECK(!labelBox(crowd[i].at, crowd[i].size, apart[i]).intersects(labelBox(crowd[k].at, crowd[k].size, apart[k])));
    }
  }
  // At the view's right edge, and beside the legend.
  CHECK(placeLabels({spot(960.0, 100.0)}, kArea, {}) == std::vector<LabelSide>({LabelSide::Left}));
  CHECK(placeLabels({spot(200.0, 100.0)}, kArea, {QRectF(220.0, 50.0, 300.0, 100.0)}) ==
        std::vector<LabelSide>({LabelSide::Left}));
  // A point out of the view keeps the side it has first.
  CHECK(placeLabels({spot(-500.0, 100.0)}, kArea, {}) == std::vector<LabelSide>({LabelSide::Right}));
}

void legendTests() {
  const QRect free(0, 126, 1028, 480);
  const QSize card(235, 83);
  constexpr int margin = 11;
  // Nothing there: the corner.
  CHECK(lowerLeftPlace(card, free, {}, margin) == QPoint(11, 606 - 11 - 83));
  // A short list of rows ends above it.
  CHECK(lowerLeftPlace(card, free, {QRect(12, 130, 170, 230)}, margin) == QPoint(11, 512));
  // Rows down to the card's place: right of them, and above the navigation
  // bar that is there.
  const QRect rows(12, 130, 160, 465);
  const QRect bar(365, 566, 257, 32);
  const QPoint beside = lowerLeftPlace(card, free, {rows, bar}, margin);
  CHECK(beside.x() == 172 + margin);
  const QRect placed(beside, card);
  CHECK(!placed.intersects(rows) && !placed.intersects(bar));
  CHECK(placed.bottom() == bar.top() - 1 - margin);
  // No room anywhere: the corner.
  CHECK(lowerLeftPlace(card, free, {QRect(0, 126, 1000, 480)}, margin) == QPoint(11, 512));
}

// The color bar dragged in the view (mitcad#8158): where it is let go when it is
// clear there, beside a card it was let go over, and in the view again when that
// became smaller.
void draggedTests() {
  const QRect free(0, 126, 1028, 480);
  const QSize card(130, 300);
  constexpr int margin = 11;
  const std::vector<QRect> cards = {QRect(12, 130, 160, 465), QRect(12, 560, 1000, 46)};
  CHECK(nearestPlace(card, free, cards, margin, QPoint(500, 200)) == QPoint(500, 200));
  const auto beside = nearestPlace(card, free, cards, margin, QPoint(100, 200));
  CHECK(beside.has_value() && beside->x() == 172 + margin && beside->y() == 200);
  const auto back = nearestPlace(card, free, cards, margin, QPoint(3000, 2000));
  CHECK(back.has_value() && QRect(*back, card).right() == free.right() - margin);
  CHECK(back.has_value() && QRect(*back, card).bottom() == 560 - 1 - margin);
  CHECK(!nearestPlace(QSize(130, 500), free, cards, margin, QPoint(500, 200)).has_value());
}

} // namespace

int viewLabelPlaceTests() {
  failures = 0;
  sideTests();
  crowdedTests();
  legendTests();
  draggedTests();
  return failures;
}
MITCAD_UNIT_TEST(viewLabelPlaceTests);
