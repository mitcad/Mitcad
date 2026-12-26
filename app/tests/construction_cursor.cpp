// SPDX-License-Identifier: MIT
// The sketch cursor's Construction (X) badge (mitcad#3652, GitHub
// mitcad/Mitcad#1252; framework/Cursors.hpp):
// - the layout: with the badge the cross, its gap, its hot spot and the
//   tool's badge stay where they are; the construction badge lies right of
//   the tool's badge, clear of it and of the arms; without it the layout is
//   the plain one (32 x 32 logical pixels, no construction rect);
// - the picture at ratio 1 and 2, plain and high-contrast, snapping or
//   not: every pixel of the plain cursor's square unchanged (the cross, the
//   snap square, the tool's badge), the badge an opaque white plate in a
//   dark outline holding construction geometry's broken diagonal (dark
//   rim, orange core, an empty gap in the middle), the same in both
//   High-contrast pointer settings;
// - the contrast: the dark rim and outline at least 3:1 against the plate
//   and against the orange (docs/ui-conventions.md, 4. Colors, rule 5);
// - the 3D view's choice: the badge only in a sketch tool with Sketch
//   precision cross on, its own cached cursor with the plain one's hot
//   spot; with the cross off (the default, mitcad#4442) the arrow.
#include "UnitTests.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QColor>
#include <QCursor>
#include <QImage>
#include <QPixmap>
#include <QRect>
#include <QString>

#include "framework/Cursors.hpp"
#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "construction_cursor.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QColor kDark(0x1b, 0x1e, 0x23);

QImage argb(const QPixmap& pixmap) { return pixmap.toImage().convertToFormat(QImage::Format_ARGB32); }

// WCAG 2.2's relative luminance and contrast ratio.
double luminance(const QColor& color) {
  const auto channel = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
  return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF()) + 0.0722 * channel(color.blueF());
}

double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

bool similar(const QColor& a, const QColor& b, int tolerance) {
  return std::abs(a.red() - b.red()) <= tolerance && std::abs(a.green() - b.green()) <= tolerance &&
         std::abs(a.blue() - b.blue()) <= tolerance && a.alpha() == 255;
}

void layoutTests() {
  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    std::fprintf(stderr, "construction layout at ratio %d\n", ratio);
    const PrecisionCursorLayout plain = precisionCursorLayout(dpr);
    const PrecisionCursorLayout badge = precisionCursorLayout(dpr, 1.0, true);
    CHECK(plain.construction.isEmpty());
    CHECK(plain.size == 32 * ratio);
    // The cross, its gap and hot spot and the tool's badge where they were.
    CHECK(badge.hotSpot == plain.hotSpot);
    CHECK(badge.gap == plain.gap);
    CHECK(badge.arms == plain.arms);
    CHECK(badge.badge == plain.badge);
    // The construction badge: as large as the tool's, 2 px right of it, on
    // its row, clear of the arms; the picture grows right and down only.
    CHECK(badge.construction.size() == plain.badge.size());
    CHECK(badge.construction.top() == plain.badge.top());
    CHECK(badge.construction.left() == plain.badge.right() + 1 + 2 * ratio);
    CHECK(!badge.construction.intersects(badge.badge));
    CHECK(!badge.construction.intersects(badge.arms));
    CHECK(badge.size == 46 * ratio);
    CHECK(QRect(0, 0, badge.size, badge.size).contains(badge.construction));
  }
  // A larger system pointer: the badge scaled with the rest.
  const PrecisionCursorLayout large = precisionCursorLayout(1.0, 1.5, true);
  CHECK(large.construction.size() == precisionCursorLayout(1.0, 1.5).badge.size());
  CHECK(large.hotSpot == precisionCursorLayout(1.0, 1.5).hotSpot);
}

void pictureTests() {
  const QString line = QStringLiteral("line");
  const QColor orange = viewColor(ColorRole::SketchConstruction, false);
  QImage badgeOf[2][2]; // [ratio - 1][high contrast]: the badge's pixels
  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    const PrecisionCursorLayout layout = precisionCursorLayout(dpr, 1.0, true);
    for (const bool highContrast : {false, true}) {
      for (const bool snapping : {false, true}) {
        std::fprintf(stderr, "construction badge at ratio %d, high contrast %d, snapping %d\n", ratio,
                     highContrast ? 1 : 0, snapping ? 1 : 0);
        const QImage plain = argb(precisionCursorPixmap(line, dpr, snapping, 1.0, highContrast));
        const QPixmap pixmap = precisionCursorPixmap(line, dpr, snapping, 1.0, highContrast, true);
        const QImage image = argb(pixmap);
        CHECK(pixmap.size() == QSize(layout.size, layout.size));
        CHECK(pixmap.devicePixelRatio() == dpr);
        // The plain cursor's square unchanged, pixel for pixel.
        int changed = 0;
        for (int y = 0; y < plain.height(); ++y) {
          for (int x = 0; x < plain.width(); ++x) {
            changed += image.pixel(x, y) != plain.pixel(x, y) ? 1 : 0;
          }
        }
        CHECK(changed == 0);
        // Nothing beyond the plain square but the construction badge.
        int outside = 0;
        for (int y = 0; y < image.height(); ++y) {
          for (int x = 0; x < image.width(); ++x) {
            const bool inPlain = x < plain.width() && y < plain.height();
            if (!inPlain && !layout.construction.contains(x, y)) {
              outside += image.pixelColor(x, y).alpha() > 0 ? 1 : 0;
            }
          }
        }
        CHECK(outside == 0);
        const QRect plate = layout.construction;
        // The dark outline in the middle of each side, the plate opaque.
        const int midX = plate.left() + plate.width() / 2;
        const int midY = plate.top() + plate.height() / 2;
        CHECK(similar(image.pixelColor(plate.left(), midY), kDark, 40));
        CHECK(similar(image.pixelColor(plate.right(), midY), kDark, 40));
        CHECK(similar(image.pixelColor(midX, plate.top()), kDark, 40));
        CHECK(similar(image.pixelColor(midX, plate.bottom()), kDark, 40));
        // The gap in the middle of the diagonal: the white plate shows.
        const QColor gap = image.pixelColor(plate.left() + plate.width() / 2 - 1, plate.top() + plate.height() / 2 - 1);
        CHECK(gap.alpha() == 255 && gap.lightness() > 235);
        // The outline as drawn against the plate as drawn.
        CHECK(contrast(image.pixelColor(plate.left(), midY), gap) >= 3.0);
        // The two dashes: a dark rim and the orange core in each half.
        int dark[2] = {0, 0};
        int core[2] = {0, 0};
        for (int y = plate.top() + ratio; y < plate.bottom() - ratio; ++y) {
          for (int x = plate.left() + ratio; x < plate.right() - ratio; ++x) {
            const QColor pixel = image.pixelColor(x, y);
            const int half = x < midX ? 0 : 1;
            // Darker than the orange by far: the rim shows beside the core.
            dark[half] += pixel.alpha() == 255 && luminance(pixel) < 0.15 ? 1 : 0;
            core[half] += similar(pixel, orange, 60) ? 1 : 0;
          }
        }
        CHECK(dark[0] > 0 && dark[1] > 0);
        CHECK(core[0] > 0 && core[1] > 0);
        if (!snapping) {
          badgeOf[ratio - 1][highContrast ? 1 : 0] = image.copy(plate);
        }
      }
    }
    // The same badge with either High-contrast pointer setting.
    CHECK(badgeOf[ratio - 1][0] == badgeOf[ratio - 1][1]);
  }
  // Contrast: the rim against the orange.
  CHECK(contrast(kDark, orange) >= 3.0);
}

void choiceTests() {
  for (const qreal dpr : {1.0, 2.0}) {
    std::fprintf(stderr, "construction view cursor at ratio %g\n", dpr);
    ViewCursorState state;
    // Outside a sketch tool the badge changes nothing.
    state.construction = true;
    CHECK(viewCursor(state, dpr).shape() == Qt::ArrowCursor);
    state.highContrast = true;
    CHECK(viewCursor(state, dpr).pixmap().cacheKey() == pointerArrowCursor(dpr).pixmap().cacheKey());
    // In a sketch tool with Sketch precision cross off (the default,
    // mitcad#4442): the arrow, the badge drawn by the sketch overlay.
    state = ViewCursorState();
    state.sketchInput = true;
    state.toolIcon = QStringLiteral("line");
    state.construction = true;
    CHECK(viewCursor(state, dpr).shape() == Qt::ArrowCursor);
    // With the cross: its own cursor, the plain one's hot spot.
    state.construction = false;
    state.sketchCross = true;
    const QCursor plain = viewCursor(state, dpr);
    state.construction = true;
    const QCursor badge = viewCursor(state, dpr);
    CHECK(badge.shape() == Qt::BitmapCursor);
    CHECK(badge.hotSpot() == plain.hotSpot());
    CHECK(badge.pixmap().cacheKey() != plain.pixmap().cacheKey());
    CHECK(badge.pixmap().cacheKey() == viewCursor(state, dpr).pixmap().cacheKey()); // built once
    CHECK(badge.pixmap().cacheKey() ==
          precisionCursor(QStringLiteral("line"), dpr, false, false, true).pixmap().cacheKey());
    CHECK(badge.pixmap().width() > plain.pixmap().width());
    // Snapping and high contrast keep the badge and the hot spot.
    state.snapping = true;
    CHECK(viewCursor(state, dpr).hotSpot() == plain.hotSpot());
    CHECK(viewCursor(state, dpr).pixmap().cacheKey() != badge.pixmap().cacheKey());
    state.highContrast = true;
    CHECK(viewCursor(state, dpr).hotSpot() == plain.hotSpot());
    CHECK(viewCursor(state, dpr).pixmap().width() == badge.pixmap().width());
    // Off again: the plain cursor itself.
    state = ViewCursorState();
    state.sketchInput = true;
    state.sketchCross = true;
    state.toolIcon = QStringLiteral("line");
    CHECK(viewCursor(state, dpr).pixmap().cacheKey() == plain.pixmap().cacheKey());
  }
}

} // namespace

int constructionCursorTests() {
  failures = 0;
  layoutTests();
  pictureTests();
  choiceTests();
  return failures;
}
MITCAD_UNIT_TEST(constructionCursorTests);
