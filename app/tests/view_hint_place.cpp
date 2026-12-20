// SPDX-License-Identifier: MIT
// Where a command's view hint is drawn (framework/ViewHintPlace,
// mitcad#2190): below the cards floating over the view's top, centered
// between the side insets, below the view's banner when one shows, and in
// the Docked layout (no insets) where it always was.
#include "UnitTests.hpp"
#include "framework/ViewHintPlace.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_hint_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

const QSizeF kPill(300.0, 30.0);

void dockedTests() {
  // No insets: 16 px from the view's top, centered on its width.
  const QRectF box = viewHintRect(QSizeF(1000.0, 700.0), QMargins(), QRectF(), kPill);
  CHECK(same(box.top(), 16.0));
  CHECK(same(box.center().x(), 500.0));
  CHECK(same(box.width(), 300.0));
  CHECK(same(box.height(), 30.0));
}

void floatingTests() {
  // The rows end 146 px below the view's top (the chrome log's "view top
  // 21, floating rows bottom 167"), the orientation cube's corner takes
  // 120 px on the right.
  const QMargins insets(0, 146, 120, 0);
  const QRectF box = viewHintRect(QSizeF(1000.0, 700.0), insets, QRectF(), kPill);
  CHECK(box.top() >= 146.0);
  CHECK(same(box.top(), 146.0 + kViewHintTop));
  // Centred between the insets, as the view's banner.
  CHECK(same(box.center().x(), (1000.0 - 120.0) / 2.0));
  CHECK(box.right() <= 1000.0 - 120.0);
}

void narrowTests() {
  // A long hint in a narrow view: as wide as the room between the insets
  // less the side margins, never over them.
  const QMargins insets(40, 100, 120, 0);
  const QRectF box = viewHintRect(QSizeF(600.0, 400.0), insets, QRectF(), QSizeF(2000.0, 30.0));
  CHECK(same(box.width(), 600.0 - 40.0 - 120.0 - 2.0 * kViewHintSide));
  CHECK(same(box.left(), 40.0 + kViewHintSide));
  CHECK(same(box.right(), 600.0 - 120.0 - kViewHintSide));
}

void bannerTests() {
  // With the view's banner shown (ModeBanner: 12 px below the insets, 30
  // high), the hint goes below it; neither covers the other.
  const QMargins insets(0, 146, 120, 0);
  const QRectF banner(300.0, 146.0 + 12.0, 280.0, 30.0);
  const QRectF box = viewHintRect(QSizeF(1000.0, 700.0), insets, banner, kPill);
  CHECK(!box.intersects(banner));
  CHECK(same(box.top(), banner.bottom() + kViewHintGap));
  // Docked: the banner at 12 px; the hint below it too.
  const QRectF docked(360.0, 12.0, 280.0, 30.0);
  const QRectF below = viewHintRect(QSizeF(1000.0, 700.0), QMargins(), docked, kPill);
  CHECK(!below.intersects(docked));
  CHECK(below.top() >= docked.bottom());
  // A hidden banner (an empty rectangle) moves nothing.
  CHECK(same(viewHintRect(QSizeF(1000.0, 700.0), insets, QRectF(), kPill).top(), 146.0 + kViewHintTop));
}

void renderMessageTests() {
  // The rendered view's message (mitcad#3054): at most 520 px wide, below
  // the rows floating over the view's top (the reported window: the rows
  // end about 150 px below the view's top), and below the banner and a
  // command's view hint when they show (their rectangles united).
  const QSizeF message(520.0, 0.0);
  const QMargins insets(0, 150, 110, 0);
  const QRectF free = viewHintRect(QSizeF(1536.0, 700.0), insets, QRectF(), message);
  CHECK(same(free.top(), 150.0 + kViewHintTop));
  CHECK(same(free.width(), 520.0));
  CHECK(same(free.center().x(), (1536.0 - 110.0) / 2.0));
  const QRectF banner(560.0, 150.0 + 12.0, 300.0, 30.0);
  const QRectF hint = viewHintRect(QSizeF(1536.0, 700.0), insets, banner, kPill);
  const QRectF below = viewHintRect(QSizeF(1536.0, 700.0), insets, banner.united(hint), message);
  CHECK(same(below.top(), hint.bottom() + kViewHintGap));
  CHECK(!below.adjusted(0.0, 0.0, 0.0, 40.0).intersects(banner));
  CHECK(!below.adjusted(0.0, 0.0, 0.0, 40.0).intersects(hint));
  // A narrow view: as wide as the room between the insets.
  const QRectF narrow = viewHintRect(QSizeF(500.0, 400.0), insets, QRectF(), message);
  CHECK(same(narrow.width(), 500.0 - 110.0 - 2.0 * kViewHintSide));
  CHECK(narrow.right() <= 500.0 - 110.0);
  // Docked: 16 px from the view's top, as before.
  CHECK(same(viewHintRect(QSizeF(1000.0, 700.0), QMargins(), QRectF(), message).top(), 16.0));
}

// The pill's height with its text wrapped at `width`: a 30 px line per
// 500 px of a 1000 px text (less its 28 px padding), as a font would.
double wrappedHeight(double width) {
  const double room = std::max(1.0, width - 28.0);
  return 30.0 * std::ceil(972.0 / room);
}

bool clearOf(const QRectF& box, const std::vector<QRectF>& obstacles) {
  for (const QRectF& obstacle : obstacles) {
    if (box.intersects(obstacle)) {
      return false;
    }
  }
  return true;
}

void freeRoomTests() {
  // mitcad#5568: the hint takes the free room between the cards over the
  // view and the orientation cube's corner with its buttons, its text
  // whole on one line where the room has it, else wrapped; never under a
  // card or the cube.
  const QSizeF line(1000.0, 30.0); // the whole text on one line, with its padding
  // A wide view (Floating at 1600 px): the Browser card along the left
  // edge below the rows, the cube's corner with its Home button at the top
  // right reaching below the rows, a card on the right below it.
  const QMargins insets(0, 146, 0, 0);
  const std::vector<QRectF> wide{QRectF(8.0, 150.0, 300.0, 500.0), QRectF(1400.0, 0.0, 200.0, 200.0),
                                 QRectF(1370.0, 170.0, 54.0, 36.0), QRectF(1290.0, 210.0, 302.0, 400.0)};
  const QRectF whole = freeViewHintRect(QSizeF(1600.0, 900.0), insets, QRectF(), line, wrappedHeight, wide);
  CHECK(same(whole.width(), 1000.0));
  CHECK(same(whole.height(), 30.0));
  CHECK(same(whole.top(), 146.0 + kViewHintTop));
  CHECK(clearOf(whole, wide));
  // As near the room's middle (800) as the cards let it.
  CHECK(whole.left() >= 308.0 + kViewHintGap);
  CHECK(whole.right() <= 1370.0 - kViewHintGap);
  // No obstacles: centred between the insets, as viewHintRect.
  const QRectF free = freeViewHintRect(QSizeF(1600.0, 900.0), insets, QRectF(), line, wrappedHeight, {});
  CHECK(same(free.center().x(), 800.0));
  CHECK(same(free.width(), 1000.0));
  // A narrow view (800 px): the same cards leave 250 px between them; the
  // text wraps there (five lines of 30 px), under neither.
  const std::vector<QRectF> narrow{QRectF(8.0, 150.0, 300.0, 500.0), QRectF(600.0, 0.0, 200.0, 200.0),
                                   QRectF(570.0, 170.0, 54.0, 36.0), QRectF(640.0, 210.0, 152.0, 400.0)};
  const QRectF wrapped = freeViewHintRect(QSizeF(800.0, 700.0), insets, QRectF(), line, wrappedHeight, narrow);
  CHECK(wrapped.width() < 1000.0);
  CHECK(wrapped.width() >= kViewHintMinWidth);
  CHECK(wrapped.height() > 30.0);
  CHECK(same(wrapped.height(), wrappedHeight(wrapped.width())));
  CHECK(clearOf(wrapped, narrow));
  CHECK(wrapped.left() >= 308.0 + kViewHintGap);
  CHECK(wrapped.right() <= 570.0 - kViewHintGap);
  // A card across the band with no room beside it: the band goes below it.
  const std::vector<QRectF> across{QRectF(0.0, 150.0, 1500.0, 100.0)};
  const QRectF below = freeViewHintRect(QSizeF(1600.0, 900.0), insets, QRectF(), line, wrappedHeight, across);
  CHECK(same(below.top(), 250.0 + kViewHintGap));
  CHECK(same(below.width(), 1000.0));
  CHECK(clearOf(below, across));
  // Docked (no insets): the cube's corner at the top right; a short hint
  // keeps its place 16 px from the view's top, centred.
  const std::vector<QRectF> cube{QRectF(850.0, 0.0, 150.0, 150.0)};
  const QRectF docked =
      freeViewHintRect(QSizeF(1000.0, 700.0), QMargins(), QRectF(), kPill, wrappedHeight, cube);
  CHECK(same(docked.top(), 16.0));
  CHECK(same(docked.center().x(), 500.0));
  // A long one beside the corner rather than under it.
  const QRectF beside =
      freeViewHintRect(QSizeF(1000.0, 700.0), QMargins(), QRectF(), QSizeF(800.0, 30.0), wrappedHeight, cube);
  CHECK(clearOf(beside, cube));
  CHECK(beside.right() <= 850.0 - kViewHintGap);
}

void narrowFloatingTests() {
  // mitcad#5724, the look review's narrow Floating window (900 x 700,
  // Place Component): the rows end at 175, the message band and the
  // timeline take the lowest 62. Beside the Browser card the band at the
  // top has too little room (the cube's corner left of the tall card), and
  // the card reaches nearly down to the message band. The pill goes below
  // the Browser card, left of the cube's corner, not back over the Browser
  // and the Home button (where it was when the band jumped below the card).
  const QMargins insets(0, 175, 0, 62);
  const std::vector<QRectF> cards{
      QRectF(12.0, 175.0, 297.0, 142.0),  // the Browser card
      QRectF(396.0, 175.0, 190.0, 190.0), // the cube's corner
      QRectF(410.0, 183.0, 30.0, 24.0),   // its Home button
      QRectF(396.0, 310.0, 24.0, 24.0),   // Pan
      QRectF(396.0, 336.0, 24.0, 24.0),   // Zoom
      QRectF(590.0, 176.0, 298.0, 404.0), // Place Component's card
      QRectF(168.0, 550.0, 256.0, 33.0),  // the navigation bar
      QRectF(12.0, 592.0, 876.0, 46.0),   // the message band
  };
  const QSizeF line(1000.0, 30.0);
  const QRectF box = freeViewHintRect(QSizeF(900.0, 700.0), insets, QRectF(), line, wrappedHeight, cards);
  CHECK(clearOf(box, cards));
  CHECK(box.top() >= 317.0 + kViewHintGap);
  CHECK(box.bottom() <= 700.0 - 62.0);
  CHECK(box.right() <= 396.0 - kViewHintGap);
  CHECK(box.width() >= kViewHintMinWidth);
  CHECK(same(box.height(), wrappedHeight(box.width())));
}

} // namespace

int viewHintPlaceTests() {
  dockedTests();
  floatingTests();
  narrowTests();
  bannerTests();
  renderMessageTests();
  freeRoomTests();
  narrowFloatingTests();
  return failures;
}
MITCAD_UNIT_TEST(viewHintPlaceTests);
