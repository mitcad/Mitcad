// SPDX-License-Identifier: MIT
// The close-up beside the pick list of Move/Copy's point picks
// (mitcad#3544, GitHub mitcad/Mitcad#1191, view/PickCloseUpPlace): beside
// the list where it has room, covering neither the list nor the area it
// enlarges, clear of the cards where it can be, smaller in a smaller view
// and none where nothing fits; the area it enlarges moved inside the view;
// points twice as far apart in it; a mark under the pointer by its reach,
// the first of marks at one place; the tile its picture is rendered from on
// the device pixels, its marks where it shows their points (mitcad#3738).
#include "UnitTests.hpp"
#include "view/PickCloseUpPlace.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_close_up.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

bool samePoint(const QPointF& a, const QPointF& b) {
  return std::abs(a.x() - b.x()) < 1e-9 && std::abs(a.y() - b.y()) < 1e-9;
}

void placeBesideTheList() {
  const QRect view(0, 0, 1000, 700);
  // The list below and to the right of the pointer, as it opens.
  const QRect list(412, 312, 200, 80);
  const std::optional<CloseUpLayout> right = closeUpLayout(QPointF(400, 300), view, view, list, {});
  CHECK(right.has_value());
  if (right) {
    CHECK(right->place == QRect(620, 312, 176, 176));
    CHECK(right->source == QRectF(356, 256, 88, 88));
    CHECK(!right->place.intersects(list));
    CHECK(!right->place.intersects(right->source.toAlignedRect()));
  }
  // A card over the right part of the view: not to the right; not to the
  // left either, where it would cover the area it enlarges; below the
  // list.
  const std::vector<QRect> card{QRect(600, 0, 400, 700)};
  const std::optional<CloseUpLayout> below = closeUpLayout(QPointF(400, 300), view, view, list, card);
  CHECK(below.has_value());
  if (below) {
    CHECK(below->place == QRect(412, 400, 176, 176));
    CHECK(!below->place.intersects(card.front()));
  }
  // A card that leaves room below the list for a smaller side only: that
  // one, clear of the card, rather than the largest under it.
  const QRect shortView(0, 0, 1000, 520);
  const std::optional<CloseUpLayout> clearSmaller =
      closeUpLayout(QPointF(400, 300), shortView, shortView, list, card);
  CHECK(clearSmaller.has_value());
  if (clearSmaller) {
    CHECK(clearSmaller->place.width() < 176);
    CHECK(!clearSmaller->place.intersects(card.front()));
  }
  // Cards everywhere: still beside the list, inside the view.
  const std::vector<QRect> everywhere{QRect(0, 0, 1000, 700)};
  const std::optional<CloseUpLayout> covered = closeUpLayout(QPointF(400, 300), view, view, list, everywhere);
  CHECK(covered.has_value());
  if (covered) {
    CHECK(covered->place == QRect(620, 312, 176, 176));
  }
  // The area without what lies over the view's edges: in a narrower one
  // with a taller list it goes elsewhere beside the list (below it), still
  // inside the area and clear of the list and the enlarged area.
  const QRect area(0, 0, 780, 700);
  const QRect tallList(412, 312, 200, 200);
  const std::optional<CloseUpLayout> left = closeUpLayout(QPointF(400, 300), view, area, tallList, {});
  CHECK(left.has_value());
  if (left) {
    CHECK(area.contains(left->place));
    CHECK(!left->place.intersects(tallList));
    CHECK(!left->place.intersects(left->source.toAlignedRect()));
  }
}

void smallViews() {
  // A small view: none of the sides has room; the list alone.
  const QRect small(0, 0, 300, 200);
  CHECK(!closeUpLayout(QPointF(150, 100), small, small, QRect(162, 112, 120, 60), {}).has_value());
  const QRect tiny(0, 0, 80, 60);
  CHECK(!closeUpLayout(QPointF(40, 30), tiny, tiny, QRect(10, 10, 60, 40), {}).has_value());
  // Room for a smaller side only: the smaller one, at the same zoom.
  const QRect middle(0, 0, 420, 330);
  const std::optional<CloseUpLayout> smaller =
      closeUpLayout(QPointF(100, 100), middle, middle, QRect(112, 112, 160, 40), {});
  CHECK(smaller.has_value());
  if (smaller) {
    CHECK(smaller->place.width() < 176);
    CHECK(smaller->place.width() == smaller->place.height());
    CHECK(std::abs(smaller->source.width() * kCloseUpZoom - smaller->place.width()) < 1e-9);
    CHECK(middle.contains(smaller->place));
  }
}

void sourceInsideTheView() {
  // The pointer at the view's lower left corner: the enlarged area moved
  // inside the view.
  const QRect view(0, 0, 1000, 700);
  const std::optional<CloseUpLayout> corner =
      closeUpLayout(QPointF(10, 690), view, view, QRect(22, 500, 150, 80), {});
  CHECK(corner.has_value());
  if (corner) {
    CHECK(corner->source == QRectF(0, 612, 88, 88));
    CHECK(corner->place == QRect(180, 500, 176, 176));
  }
}

void pointsApart() {
  const QRectF source(356, 256, 88, 88);
  CHECK(samePoint(closeUpPoint(QPointF(400, 300), source), QPointF(88, 88)));
  CHECK(samePoint(closeUpPoint(QPointF(356, 256), source), QPointF(0, 0)));
  // Two points 4 pixels apart on the screen are 8 apart in the close-up.
  const QPointF a = closeUpPoint(QPointF(398, 300), source);
  const QPointF b = closeUpPoint(QPointF(402, 300), source);
  CHECK(std::abs((b - a).x() - 8.0) < 1e-9);
}

void marksUnderThePointer() {
  // Two candidates at one place (marks 0 and 2) and one beside them.
  const std::vector<QPointF> marks{QPointF(10, 10), QPointF(30, 10), QPointF(10, 10)};
  CHECK(closeUpMarkAt(marks, QPointF(11, 11)) == 0);
  CHECK(closeUpMarkAt(marks, QPointF(28, 10)) == 1);
  CHECK(closeUpMarkAt(marks, QPointF(10, 10 + kCloseUpReach)) == 0);
  CHECK(closeUpMarkAt(marks, QPointF(10, 10.5 + kCloseUpReach)) == -1);
  CHECK(closeUpMarkAt(marks, QPointF(50, 50)) == -1);
  CHECK(closeUpMarkAt({}, QPointF(10, 10)) == -1);
  // Of two marks within reach, the nearer.
  const std::vector<QPointF> close{QPointF(10, 10), QPointF(16, 10)};
  CHECK(closeUpMarkAt(close, QPointF(14, 10)) == 1);
  CHECK(closeUpMarkAt(close, QPointF(12, 10)) == 0);
}

void marksAtOnePlace() {
  // The case of mitcad#3544's first check: corners a fraction of a pixel
  // apart on the screen (the nearest row 0, a hidden corner behind it row
  // 3, its projection rounded 0.3 px away). Row 0's mark stands for both,
  // so the pointer on it is over row 0, never the hidden one.
  const std::vector<QPointF> marks{QPointF(755.2, 440.1), QPointF(755.1, 443.0), QPointF(753.0, 439.0),
                                   QPointF(755.0, 440.3)};
  const std::vector<int> kept = closeUpDistinctMarks(marks);
  CHECK(kept == (std::vector<int>{0, 1, 2}));
  std::vector<QPointF> shown;
  for (const int index : kept) {
    shown.push_back(marks[static_cast<std::size_t>(index)]);
  }
  CHECK(closeUpMarkAt(shown, QPointF(755, 440)) == 0);
  // Apart by one pixel of the view (two in the close-up) or more: marks of
  // their own.
  CHECK(closeUpDistinctMarks({QPointF(0, 0), QPointF(kCloseUpSharedPlace, 0)}) == (std::vector<int>{0, 1}));
  CHECK(closeUpDistinctMarks({}).empty());
}

void tileAtTheDevicePixels() {
  // mitcad#3738: the tile the picture is rendered from, in device pixels
  // of the view enlarged twice. At ratio 1 and an area on whole pixels it
  // is the area itself.
  const QSize view(1000, 700);
  const std::optional<CloseUpTile> whole = closeUpTile(QRectF(356, 256, 88, 88), view, 1.0, kCloseUpZoom);
  CHECK(whole.has_value());
  if (whole) {
    CHECK(whole->total == QSize(2000, 1400));
    CHECK(whole->tile == QRect(712, 512, 176, 176));
    CHECK(whole->drawn == QRectF(356, 256, 88, 88));
  }
  // At ratio 2: twice the pixels for the same area.
  const std::optional<CloseUpTile> retina = closeUpTile(QRectF(356, 256, 88, 88), view, 2.0, kCloseUpZoom);
  CHECK(retina.has_value());
  if (retina) {
    CHECK(retina->total == QSize(4000, 2800));
    CHECK(retina->tile == QRect(1424, 1024, 352, 352));
    CHECK(retina->drawn == QRectF(356, 256, 88, 88));
  }
  // At ratio 1.25 a pointer between pixels puts the area's corner between
  // the enlarged view's pixels (355.3 x 2.5 = 888.25): the tile starts at
  // 888, and what it shows starts a tenth of a widget pixel earlier. A
  // point is marked where the picture shows it: its device pixel in the
  // tile over the ratio, which the mark placed by `source` missed by a
  // fifth of a pixel of the close-up each way.
  const QRectF source(355.3, 256.1, 88, 88);
  const std::optional<CloseUpTile> scaled = closeUpTile(source, view, 1.25, kCloseUpZoom);
  CHECK(scaled.has_value());
  if (scaled) {
    CHECK(scaled->total == QSize(2500, 1750));
    CHECK(scaled->tile == QRect(888, 640, 220, 220));
    CHECK(std::abs(scaled->drawn.left() - 355.2) < 1e-9);
    CHECK(std::abs(scaled->drawn.top() - 256.0) < 1e-9);
    CHECK(std::abs(scaled->drawn.width() - 88.0) < 1e-9);
    const QPointF point(380.0, 300.0);
    // Where the picture shows the point, in the close-up's pixels.
    const QPointF shown((point.x() * 2.5 - scaled->tile.left()) / 1.25,
                        (point.y() * 2.5 - scaled->tile.top()) / 1.25);
    CHECK(samePoint(closeUpPoint(point, scaled->drawn), shown));
    CHECK(!samePoint(closeUpPoint(point, source), shown));
  }
  // Nothing to render: an empty area, an area outside the view.
  CHECK(!closeUpTile(QRectF(), view, 1.0, kCloseUpZoom).has_value());
  CHECK(!closeUpTile(QRectF(-10, 0, 88, 88), view, 1.0, kCloseUpZoom).has_value());
}

} // namespace

int pickCloseUpTests() {
  failures = 0;
  placeBesideTheList();
  smallViews();
  sourceInsideTheView();
  pointsApart();
  marksUnderThePointer();
  marksAtOnePlace();
  tileAtTheDevicePixels();
  return failures;
}

MITCAD_UNIT_TEST(pickCloseUpTests);
