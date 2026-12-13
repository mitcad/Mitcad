// SPDX-License-Identifier: MIT
// Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576;
// framework/PointerNotice.hpp): where the notice goes beside the pointer.
// Close puts it as near the pointer as it fits without covering the
// pointer; Auto also keeps it clear of the place the action was asked for
// (a Browser row across its panel, a zone around a timeline item); both
// stay within the display's usable area at its edges and corners, a second
// display's at negative coordinates too, and there is no place when the
// notice does not fit. The preference's ids and its log text.
#include "UnitTests.hpp"
#include "framework/PointerNotice.hpp"

#include <algorithm>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pointer_notice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QSize kNotice(300, 40);
const QRect kScreen(0, 0, 1920, 1040); // a taskbar below

std::optional<QRect> place(const QPoint& pointer, const QRect& target, PointerNoticePlace how,
                           const QRect& available = kScreen, const QSize& size = kNotice) {
  return placePointerNotice(size, pointer, pointerCursorBox(pointer), pointerProtectedZone(pointer, target),
                            available, how);
}

void preferenceTests() {
  CHECK(pointerNoticePlaceId(PointerNoticePlace::Close) == QStringLiteral("close"));
  CHECK(pointerNoticePlaceId(PointerNoticePlace::Auto) == QStringLiteral("auto"));
  CHECK(pointerNoticePlaceFromId(QStringLiteral("close")) == PointerNoticePlace::Close);
  CHECK(pointerNoticePlaceFromId(QStringLiteral("auto")) == PointerNoticePlace::Auto);
  CHECK(!pointerNoticePlaceFromId(QStringLiteral("near")).has_value());
  // The defaults the reporter asked for: off, 1000 ms, Auto.
  const PointerWarnings defaults;
  CHECK(!defaults.on);
  CHECK(defaults.ms == 1000);
  CHECK(defaults.place == PointerNoticePlace::Auto);
  CHECK(defaults.describe() == QStringLiteral("off, 1000 ms, auto"));
  PointerWarnings chosen;
  chosen.on = true;
  chosen.ms = 2500;
  chosen.place = PointerNoticePlace::Close;
  CHECK(chosen != defaults);
  CHECK(chosen.describe() == QStringLiteral("on, 2500 ms, close"));
}

void closeTests() {
  // In the middle of the display: as near the pointer as it goes, clear of
  // the pointer, within the display.
  const QPoint pointer(900, 500);
  const std::optional<QRect> near = place(pointer, QRect(), PointerNoticePlace::Close);
  CHECK(near.has_value());
  if (near) {
    CHECK(!near->intersects(pointerCursorBox(pointer)));
    CHECK(kScreen.contains(*near));
    CHECK(near->size() == kNotice);
    // Above the pointer, centred on it, a few pixels clear of the pointer.
    CHECK(near->bottom() < pointer.y());
    CHECK(pointer.y() - near->bottom() <= 20);
    CHECK(near->center().x() >= pointer.x() - 2 && near->center().x() <= pointer.x() + 2);
  }
  // At the top edge: no room above, so beside the pointer, moved down into
  // the display.
  const QPoint top(900, 5);
  const std::optional<QRect> beside = place(top, QRect(), PointerNoticePlace::Close);
  CHECK(beside.has_value());
  if (beside) {
    CHECK(beside->top() >= kScreen.top());
    CHECK(beside->right() < top.x() || beside->left() > top.x());
    CHECK(!beside->intersects(pointerCursorBox(top)));
    CHECK(kScreen.contains(*beside));
  }
  // In the top right corner: moved along the edge into the display.
  const QPoint corner(1915, 3);
  const std::optional<QRect> inCorner = place(corner, QRect(), PointerNoticePlace::Close);
  CHECK(inCorner.has_value());
  if (inCorner) {
    CHECK(kScreen.contains(*inCorner));
    CHECK(!inCorner->intersects(pointerCursorBox(corner)));
  }
  // At the bottom left corner, above the taskbar.
  const QPoint low(2, 1035);
  const std::optional<QRect> inLow = place(low, QRect(), PointerNoticePlace::Close);
  CHECK(inLow.has_value());
  if (inLow) {
    CHECK(kScreen.contains(*inLow));
    CHECK(!inLow->intersects(pointerCursorBox(low)));
  }
}

void autoTests() {
  // A Browser row across its panel: Auto keeps clear of the row and of the
  // zone around the click, Close only of the pointer.
  const QRect row(10, 300, 280, 24);
  const QPoint pointer(120, 312);
  const QRect zone = pointerProtectedZone(pointer, row);
  CHECK(zone.contains(row));
  CHECK(zone.contains(pointer));
  const std::optional<QRect> clear = place(pointer, row, PointerNoticePlace::Auto);
  CHECK(clear.has_value());
  if (clear) {
    CHECK(!clear->intersects(zone));
    CHECK(!clear->intersects(row));
    CHECK(!clear->intersects(pointerCursorBox(pointer)));
    CHECK(kScreen.contains(*clear));
  }
  const std::optional<QRect> close = place(pointer, row, PointerNoticePlace::Close);
  CHECK(close.has_value());
  if (clear && close) {
    // Close is never farther from the pointer than Auto.
    const auto distance = [&pointer](const QRect& rect) {
      const int dx = std::max({rect.left() - pointer.x(), 0, pointer.x() - rect.right()});
      const int dy = std::max({rect.top() - pointer.y(), 0, pointer.y() - rect.bottom()});
      return dx * dx + dy * dy;
    };
    CHECK(distance(*close) <= distance(*clear));
  }
  // No target (a key's action over the 3D view): a zone around the point.
  const QPoint view(1000, 600);
  const std::optional<QRect> aroundPoint = place(view, QRect(), PointerNoticePlace::Auto);
  CHECK(aroundPoint.has_value());
  if (aroundPoint) {
    CHECK(!aroundPoint->intersects(pointerProtectedZone(view, QRect())));
  }
  // A timeline item at the bottom edge: above it.
  const QRect item(600, 1000, 40, 36);
  const QPoint onItem(620, 1018);
  const std::optional<QRect> aboveItem = place(onItem, item, PointerNoticePlace::Auto);
  CHECK(aboveItem.has_value());
  if (aboveItem) {
    CHECK(aboveItem->bottom() < item.top());
    CHECK(kScreen.contains(*aboveItem));
  }
}

void displayTests() {
  // A second display left of the first, at negative coordinates (a
  // detached Timeline there): within its own usable area.
  const QRect second(-2560, -200, 2560, 1400);
  const QPoint pointer(-2550, 1180);
  const QRect item(-2556, 1170, 60, 28);
  for (const PointerNoticePlace how : {PointerNoticePlace::Close, PointerNoticePlace::Auto}) {
    const std::optional<QRect> there = place(pointer, item, how, second);
    CHECK(there.has_value());
    if (there) {
      CHECK(second.contains(*there));
      CHECK(!there->intersects(pointerCursorBox(pointer)));
    }
  }
  // No room: a notice larger than the display, or a display too small to
  // keep clear of the pointer, has no place (the band shows it instead).
  CHECK(!place(QPoint(100, 100), QRect(), PointerNoticePlace::Close, QRect(0, 0, 200, 200)).has_value());
  CHECK(!place(QPoint(150, 30), QRect(), PointerNoticePlace::Close, QRect(0, 0, 320, 60)).has_value());
  CHECK(!placePointerNotice(QSize(), QPoint(10, 10), pointerCursorBox(QPoint(10, 10)), QRect(), kScreen,
                            PointerNoticePlace::Close)
             .has_value());
}

void cursorTests() {
  // The box covers an arrow down and right of its hot spot and a cross
  // around it.
  const QPoint pointer(500, 500);
  const QRect box = pointerCursorBox(pointer);
  CHECK(box.contains(pointer));
  CHECK(box.contains(pointer + QPoint(16, 24)));
  CHECK(box.contains(pointer - QPoint(10, 10)));
}

} // namespace

int pointerNoticeTests() {
  failures = 0;
  preferenceTests();
  cursorTests();
  closeTests();
  autoTests();
  displayTests();
  return failures;
}
MITCAD_UNIT_TEST(pointerNoticeTests);
