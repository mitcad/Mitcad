// SPDX-License-Identifier: MIT
// The sketch editor's idle pen (mitcad#3609, cloud report #1255;
// framework/Cursors.hpp):
// - the 3D view's cursor choice: in a sketch being edited the pen where
//   the arrow would be, with either High-contrast pointer value; a sketch
//   tool's precision cross, the hand and the move cursor before it; the
//   arrow again outside the sketch;
// - the tool's badges beside the arrow (mitcad#4442): above right of the
//   hot spot, clear of the arrow and the inferred glyph, the cross's own
//   badges pixel for pixel at ratio 1 and 2, painted where the layout
//   says.
#include "UnitTests.hpp"

#include <cstdio>

#include <QCursor>
#include <QImage>
#include <QPainter>
#include <QPixmap>
#include <QPointF>
#include <QRect>
#include <QString>

#include "framework/Cursors.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_pen_cursor.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QImage argb(const QPixmap& pixmap) { return pixmap.toImage().convertToFormat(QImage::Format_ARGB32); }

int opaquePixels(const QImage& image, const QRect& rect) {
  int count = 0;
  const QRect inside = rect.intersected(image.rect());
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      count += image.pixelColor(x, y).alpha() > 0 ? 1 : 0;
    }
  }
  return count;
}

void choiceTests() {
  for (const qreal dpr : {1.0, 2.0}) {
    std::fprintf(stderr, "sketch pen choice at ratio %g\n", dpr);
    for (const bool highContrast : {false, true}) {
      ViewCursorState state;
      state.highContrast = highContrast;
      // Outside a sketch: the arrow as before.
      const QCursor arrow = viewCursor(state, dpr);
      CHECK(highContrast ? arrow.shape() == Qt::BitmapCursor : arrow.shape() == Qt::ArrowCursor);
      // A sketch edited, no tool, Sketch pen pointer on: the pen, its tip
      // the hot spot.
      state.sketchEditing = true;
      state.sketchPen = true;
      state.sketchCross = true;
      const QCursor pen = viewCursor(state, dpr);
      CHECK(pen.shape() == Qt::BitmapCursor);
      CHECK(pen.hotSpot() == sketchPenLayout(dpr, pointerScale()).hotSpot);
      CHECK(pen.pixmap().devicePixelRatio() == dpr);
      CHECK(pen.pixmap().cacheKey() == sketchPenCursor(dpr, highContrast).pixmap().cacheKey()); // built once
      if (highContrast) {
        CHECK(pen.pixmap().cacheKey() != arrow.pixmap().cacheKey());
        CHECK(pen.pixmap().cacheKey() != sketchPenCursor(dpr, false).pixmap().cacheKey());
      }
      // A sketch tool: its precision cross, as before.
      state.sketchInput = true;
      state.toolIcon = QStringLiteral("line");
      const QCursor cross = viewCursor(state, dpr);
      CHECK(cross.pixmap().cacheKey() ==
            precisionCursor(QStringLiteral("line"), dpr, false, highContrast).pixmap().cacheKey());
      state.snapping = true;
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() ==
            precisionCursor(QStringLiteral("line"), dpr, true, highContrast).pixmap().cacheKey());
      // The tool ended: the pen again.
      state.sketchInput = false;
      state.snapping = false;
      state.toolIcon.clear();
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() == pen.pixmap().cacheKey());
      // The move cursor and the hand stay before it.
      state.drag = true;
      CHECK(viewCursor(state, dpr).shape() == Qt::SizeAllCursor);
      state.hand = ViewHand::Open;
      CHECK(viewCursor(state, dpr).shape() == Qt::OpenHandCursor);
      // The sketch finished: the arrow again.
      state = ViewCursorState();
      state.highContrast = highContrast;
      CHECK(viewCursor(state, dpr).shape() == arrow.shape());
    }
  }
}

// The tool's badges beside the arrow (mitcad#4442; pointerBadgeLayout,
// pointerBadgesPixmap, paintPointerBadges): 12 px plates above right of the
// hot spot, clear of the arrow (below right of its tip, up to twice the
// standard size), of the inferred glyph (above left) and of the value
// fields and marks (below right); drawn as the precision cross draws them,
// at ratio 1 and 2; nothing without a known icon or the construction
// badge.
void badgeTests() {
  for (const qreal scale : {1.0, 1.5, 2.0}) {
    for (const bool construction : {false, true}) {
      const PointerBadgeLayout layout = pointerBadgeLayout(scale, construction);
      CHECK(layout.badge.width() == qRound(12.0 * scale) && layout.badge.height() == layout.badge.width());
      // Above the tip, right of it: none of the arrow's picture (which
      // starts at the tip and goes down and right) and nothing left of it.
      CHECK(layout.badge.bottom() < 0);
      CHECK(layout.badge.left() > 0);
      CHECK(layout.construction.isEmpty() == !construction);
      if (construction) {
        CHECK(layout.construction.top() == layout.badge.top());
        CHECK(layout.construction.left() > layout.badge.right());
        CHECK(!layout.construction.intersects(layout.badge));
      }
    }
  }
  // Clear of the arrow's picture at its largest (24 x 24 logical pixels at
  // the standard size, twice that at most, from 2 px above and left of the
  // tip) and of the inferred glyph above left of the pointer (-34,-30,
  // 15 x 15, SketchOverlay::paintPreview).
  const PointerBadgeLayout largest = pointerBadgeLayout(2.0, true);
  CHECK(!largest.badge.intersects(QRect(-4, 0, 48, 48)));
  CHECK(!largest.construction.intersects(QRect(-4, 0, 48, 48)));
  CHECK(!pointerBadgeLayout(1.0).badge.intersects(QRect(-34, -30, 15, 15)));

  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    std::fprintf(stderr, "sketch pointer badges at ratio %d\n", ratio);
    const QPixmap plain = pointerBadgesPixmap(QStringLiteral("line"), dpr);
    CHECK(!plain.isNull());
    CHECK(plain.devicePixelRatio() == dpr);
    CHECK(plain.width() == 12 * ratio && plain.height() == 12 * ratio);
    // The cross's own badge, pixel for pixel: its picture's badge rect.
    const PrecisionCursorLayout cross = precisionCursorLayout(dpr);
    const QImage crossImage = argb(precisionCursorPixmap(QStringLiteral("line"), dpr, false)).copy(cross.badge);
    CHECK(argb(plain) == crossImage);
    // With the construction badge: both plates in one row, as the cross's.
    const QPixmap both = pointerBadgesPixmap(QStringLiteral("line"), dpr, 1.0, true);
    const PrecisionCursorLayout crossBoth = precisionCursorLayout(dpr, 1.0, true);
    CHECK(both.height() == plain.height());
    CHECK(both.width() == crossBoth.construction.right() + 1 - crossBoth.badge.left());
    const QImage bothCross = argb(precisionCursorPixmap(QStringLiteral("line"), dpr, false, 1.0, false, true))
                                 .copy(QRect(crossBoth.badge.topLeft(), crossBoth.construction.bottomRight()));
    CHECK(argb(both) == bothCross);
    // Nothing to show: no pixmap; the construction badge alone is shown.
    CHECK(pointerBadgesPixmap(QString(), dpr).isNull());
    CHECK(pointerBadgesPixmap(QStringLiteral("no-such-icon"), dpr).isNull());
    CHECK(!pointerBadgesPixmap(QString(), dpr, 1.0, true).isNull());

    // Painted where the layout says, from the pointer's place, at the
    // painter's ratio.
    // Room for the badge at twice the standard pointer size.
    QImage canvas(96 * ratio, 96 * ratio, QImage::Format_ARGB32_Premultiplied);
    canvas.setDevicePixelRatio(dpr);
    canvas.fill(Qt::transparent);
    {
      QPainter painter(&canvas);
      paintPointerBadges(painter, QPointF(20.0, 40.0), QStringLiteral("line"), false);
    }
    const PointerBadgeLayout layout = pointerBadgeLayout(pointerScale());
    const QRect expected = layout.badge.translated(20, 40);
    const QImage painted = canvas.convertToFormat(QImage::Format_ARGB32);
    const QRect device(expected.topLeft() * ratio, expected.size() * ratio);
    CHECK(opaquePixels(painted, device) > 0);
    CHECK(opaquePixels(painted, painted.rect()) == opaquePixels(painted, device));
    // The hot spot's place itself and the arrow's below it stay clear.
    CHECK(opaquePixels(painted, QRect(20 * ratio, 40 * ratio, 24 * ratio, 24 * ratio)) == 0);
  }
}

} // namespace

int sketchPenCursorTests() {
  failures = 0;
  choiceTests();
  badgeTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchPenCursorTests);
