// SPDX-License-Identifier: MIT
// The sketch editor's idle pen (mitcad#3609, cloud report #1255;
// framework/Cursors.hpp):
// - the 3D view's cursor choice: in a sketch being edited the pen where
//   the arrow would be, with either High-contrast pointer value; a sketch
//   tool's precision cross, the hand and the move cursor before it; the
//   arrow again outside the sketch;
// - Sketch pen pointer off (mitcad#3911): the arrow of either contrast in
//   a sketch being edited, the cross, the hand and the move cursor
//   unchanged, the pen again when it is turned on;
// - the defaults (mitcad#4442): Sketch pen pointer and Sketch precision
//   cross off, the arrow of either contrast idle and in a tool, each
//   preference bringing back its pointer;
// - the tool's badges beside the arrow (mitcad#4442): above right of the
//   hot spot, clear of the arrow and the inferred glyph, the cross's own
//   badges pixel for pixel at ratio 1 and 2, painted where the layout
//   says;
// - the pen at ratio 1 and 2: 24 x 24 logical pixels drawn at the ratio,
//   its tip the hot spot at 2,21 with a dark lead, the wood light, the
//   body in the sketch pencil's violet, a white halo (opaque with the
//   high-contrast pointer), nothing cut off at the picture's edges; a
//   larger system pointer scales the picture and the tip with it.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>

#include <QColor>
#include <QCursor>
#include <QImage>
#include <QPainter>
#include <QPixmap>
#include <QPointF>
#include <QRect>
#include <QSizeF>
#include <QString>

#include "framework/Cursors.hpp"
#include "framework/Icons.hpp"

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

int opaquePixels(const QImage& image, const QRect& rect, int minimumAlpha = 1) {
  int count = 0;
  const QRect inside = rect.intersected(image.rect());
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      count += image.pixelColor(x, y).alpha() >= minimumAlpha ? 1 : 0;
    }
  }
  return count;
}

// The device pixel at `along` logical pixels up the pen's axis from its
// tip (45 degrees up and to the right), at ratio `ratio`.
QPoint alongAxis(const SketchPenLayout& layout, int ratio, qreal along) {
  const qreal s = std::sqrt(0.5);
  const QPointF tip(layout.hotSpot.x() + 0.5 / ratio, layout.hotSpot.y() + 0.5 / ratio);
  const QPointF at = tip + QPointF(s * along, -s * along);
  return QPoint(static_cast<int>(std::floor(at.x() * ratio)), static_cast<int>(std::floor(at.y() * ratio)));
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

// The defaults (mitcad#4442): Sketch pen pointer and Sketch precision
// cross off. A sketch being edited and a running sketch tool show the
// view's idle arrow of the chosen contrast, never the pen, the cross or
// Qt's CrossCursor; turning each on brings back the pen and the cross.
void defaultTests() {
  const ViewCursorState defaults;
  CHECK(!defaults.sketchPen);
  CHECK(!defaults.sketchCross);
  for (const qreal dpr : {1.0, 2.0}) {
    std::fprintf(stderr, "sketch pointer defaults at ratio %g\n", dpr);
    for (const bool highContrast : {false, true}) {
      ViewCursorState state;
      state.highContrast = highContrast;
      const QCursor arrow = viewCursor(state, dpr);
      const auto isArrow = [&arrow, highContrast](const QCursor& shown) {
        return highContrast ? shown.pixmap().cacheKey() == arrow.pixmap().cacheKey()
                            : shown.shape() == Qt::ArrowCursor;
      };
      state.sketchEditing = true;
      CHECK(isArrow(viewCursor(state, dpr)));
      state.sketchInput = true;
      state.toolIcon = QStringLiteral("line");
      CHECK(isArrow(viewCursor(state, dpr)));
      CHECK(viewCursor(state, dpr).shape() != Qt::CrossCursor);
      // Snapping and the construction badge leave the arrow as it is: the
      // overlay draws them.
      state.snapping = true;
      state.construction = true;
      CHECK(isArrow(viewCursor(state, dpr)));
      // The cross on: the precision cross with its badge again.
      state.sketchCross = true;
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() ==
            precisionCursor(QStringLiteral("line"), dpr, true, highContrast, true).pixmap().cacheKey());
      // The pen on: the pen when the tool ends.
      state.sketchInput = false;
      state.snapping = false;
      state.construction = false;
      state.toolIcon.clear();
      CHECK(isArrow(viewCursor(state, dpr)));
      state.sketchPen = true;
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() == sketchPenCursor(dpr, highContrast).pixmap().cacheKey());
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

// Preferences › Display › Sketch pen pointer off (mitcad#3911): a sketch
// being edited shows the idle arrow of the chosen contrast where the pen
// would be; the precision cross, its snap square and construction badge,
// the hand and the move cursor as with the pen; on again, the pen.
void noPenTests() {
  for (const qreal dpr : {1.0, 2.0}) {
    std::fprintf(stderr, "sketch pen pointer off at ratio %g\n", dpr);
    for (const bool highContrast : {false, true}) {
      ViewCursorState outside;
      outside.highContrast = highContrast;
      const QCursor arrow = viewCursor(outside, dpr);
      ViewCursorState state;
      state.highContrast = highContrast;
      state.sketchEditing = true;
      state.sketchPen = false;
      state.sketchCross = true;
      // Idle in the sketch: the arrow of the contrast, as outside it.
      const QCursor idle = viewCursor(state, dpr);
      CHECK(idle.shape() == arrow.shape());
      if (highContrast) {
        CHECK(idle.shape() == Qt::BitmapCursor);
        CHECK(idle.pixmap().cacheKey() == pointerArrowCursor(dpr).pixmap().cacheKey());
        CHECK(idle.hotSpot() == pointerArrowLayout(dpr, pointerScale()).hotSpot);
      } else {
        CHECK(idle.shape() == Qt::ArrowCursor);
      }
      CHECK(idle.pixmap().cacheKey() != sketchPenCursor(dpr, highContrast).pixmap().cacheKey());
      // A sketch tool: its precision cross as with the pen.
      state.sketchInput = true;
      state.toolIcon = QStringLiteral("line");
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() ==
            precisionCursor(QStringLiteral("line"), dpr, false, highContrast).pixmap().cacheKey());
      state.snapping = true;
      state.construction = true;
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() ==
            precisionCursor(QStringLiteral("line"), dpr, true, highContrast, true).pixmap().cacheKey());
      // The tool ended: the arrow again, not the pen.
      state.sketchInput = false;
      state.snapping = false;
      state.construction = false;
      state.toolIcon.clear();
      CHECK(viewCursor(state, dpr).shape() == arrow.shape());
      // The hand and the move cursor as before.
      state.drag = true;
      CHECK(viewCursor(state, dpr).shape() == Qt::SizeAllCursor);
      state.hand = ViewHand::Closed;
      CHECK(viewCursor(state, dpr).shape() == Qt::ClosedHandCursor);
      // On again: the pen at once.
      state.drag = false;
      state.hand = ViewHand::None;
      state.sketchPen = true;
      CHECK(viewCursor(state, dpr).pixmap().cacheKey() == sketchPenCursor(dpr, highContrast).pixmap().cacheKey());
      // Outside a sketch the preference changes nothing.
      outside.sketchPen = false;
      CHECK(viewCursor(outside, dpr).shape() == arrow.shape());
    }
  }
}

void pictureTests() {
  QColor violet = iconRoleColour(IconRole::SketchAccent, false, true);
  violet.setAlpha(255);
  CHECK(violet.rgb() == QColor(0x92, 0x2f, 0xc0).rgb());
  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    std::fprintf(stderr, "sketch pen at ratio %d\n", ratio);
    const SketchPenLayout layout = sketchPenLayout(dpr);
    // 24 x 24 logical pixels drawn at the ratio; the tip at 2,21.
    CHECK(layout.size == 24 * ratio);
    CHECK(layout.hotSpot == QPoint(2, 21));
    for (const bool highContrast : {false, true}) {
      const QPixmap pixmap = sketchPenPixmap(dpr, 1.0, highContrast);
      const QImage image = argb(pixmap);
      CHECK(pixmap.width() == layout.size && pixmap.height() == layout.size);
      CHECK(pixmap.devicePixelRatio() == dpr);
      CHECK(pixmap.deviceIndependentSize() == QSizeF(24, 24));
      // The tip: the hot spot's device pixel, the dark lead, opaque.
      const QColor tip = image.pixelColor(layout.hotSpot.x() * ratio, layout.hotSpot.y() * ratio);
      CHECK(tip.alpha() > 200 && tip.lightness() < 160);
      // The sharpened wood light, the body violet.
      const QColor wood = image.pixelColor(alongAxis(layout, ratio, 4.0));
      CHECK(wood.alpha() == 255 && wood.lightness() > 230);
      CHECK(image.pixelColor(alongAxis(layout, ratio, 11.0)) == violet);
      // Nothing in the corners away from the pen, the bottom left one
      // beside its tip's halo included.
      CHECK(image.pixelColor(0, 0).alpha() == 0);
      CHECK(image.pixelColor(layout.size - 1, layout.size - 1).alpha() == 0);
      CHECK(image.pixelColor(0, layout.size - 1).alpha() == 0);
      // Not cut off, and compact: the pen with its halo within the
      // picture's 20 left columns and below its 4 top rows.
      CHECK(opaquePixels(image, QRect(0, 0, layout.size, 4 * ratio)) == 0);
      CHECK(opaquePixels(image, QRect(20 * ratio, 0, layout.size, layout.size)) == 0);
    }
    // The high-contrast pen: the same drawing with an opaque, wider halo.
    const QImage plain = argb(sketchPenPixmap(dpr, 1.0, false));
    const QImage strong = argb(sketchPenPixmap(dpr, 1.0, true));
    CHECK(opaquePixels(strong, strong.rect(), 255) > opaquePixels(plain, plain.rect(), 255));
    CHECK(opaquePixels(strong, strong.rect()) > opaquePixels(plain, plain.rect()));
    CHECK(strong.pixelColor(alongAxis(layout, ratio, 11.0)) == plain.pixelColor(alongAxis(layout, ratio, 11.0)));
    // The plain halo: white, translucent (at most 85 %), beside the
    // outline.
    int halo = 0;
    for (int y = 0; y < plain.height(); ++y) {
      for (int x = 0; x < plain.width(); ++x) {
        const QColor c = plain.pixelColor(x, y);
        halo += c.alpha() > 0 && c.alpha() <= 230 && c.lightness() > 240 ? 1 : 0;
      }
    }
    CHECK(halo > 0);
  }
  // A larger system pointer makes a larger pen, the tip scaled with it.
  const SketchPenLayout large = sketchPenLayout(1.0, 1.5);
  CHECK(large.size == 36 && large.hotSpot == QPoint(3, 32));
  const SketchPenLayout largest = sketchPenLayout(2.0, 2.0);
  CHECK(largest.size == 96 && largest.hotSpot == QPoint(4, 43));
}

} // namespace

int sketchPenCursorTests() {
  failures = 0;
  choiceTests();
  noPenTests();
  defaultTests();
  badgeTests();
  pictureTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchPenCursorTests);
