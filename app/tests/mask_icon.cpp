// SPDX-License-Identifier: MIT
// The mask icons of a choice's pictures (mitcad#2758, GitHub
// mitcad/Mitcad#821: Edit Text's font sample was a fixed dark grey that
// hardly showed on the dark theme): the mask's coverage is drawn in the
// palette's text colour, readable on the panels and the open list of either
// theme; the same icon takes the new colour after a theme change; a
// selected row's sample takes the accent's text colour; the mask is fitted
// into the size asked, at the screen's pixel ratio.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include "framework/Theme.hpp"

#include <cstdio>

#include <QApplication>
#include <QColor>
#include <QIcon>
#include <QImage>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QRect>
#include <QSize>
#include <QSizeF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mask_icon.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A mask as the font chooser makes it: 96 pixels at ratio 2, opaque black
// in its middle (a sample's letters; a block, so that no font is needed),
// clear around it.
QImage sampleMask() {
  QImage mask(96, 96, QImage::Format_ARGB32_Premultiplied);
  mask.setDevicePixelRatio(2.0);
  mask.fill(Qt::transparent);
  QPainter painter(&mask);
  // In logical units (the image's ratio is 2): pixels 24 to 72.
  painter.fillRect(QRect(12, 12, 24, 24), Qt::black);
  return mask;
}

// The colour of the icon's most opaque pixel, unpremultiplied, and that
// alpha.
QColor ink(const QIcon& icon, QIcon::Mode mode, int* alpha = nullptr) {
  const QImage image = icon.pixmap(QSize(24, 24), 1.0, mode).toImage().convertToFormat(QImage::Format_ARGB32);
  QColor best(Qt::transparent);
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (pixel.alpha() > best.alpha()) {
        best = pixel;
      }
    }
  }
  if (alpha != nullptr) {
    *alpha = best.alpha();
  }
  best.setAlpha(255);
  return best;
}

// The sample is readable on what it is drawn on: the panels' surface, the
// closed field (a button) and the open list (the base), at least 4.5:1 as
// text (docs/ui-conventions.md "Colors").
void readableOn(const QColor& sample, const QPalette& palette, bool dark) {
  CHECK(contrastRatio(sample, themeColor(ColorRole::Surface, dark)) >= 4.5);
  CHECK(contrastRatio(sample, palette.color(QPalette::Button)) >= 4.5);
  CHECK(contrastRatio(sample, palette.color(QPalette::Base)) >= 4.5);
}

void themeTests() {
  const QPalette before = QApplication::palette();
  const QIcon icon = maskIcon(sampleMask());
  CHECK(!icon.isNull());

  QApplication::setPalette(themePalette(false));
  int alpha = 0;
  const QColor light = ink(icon, QIcon::Normal, &alpha);
  CHECK(alpha == 255);
  CHECK(light.rgb() == QApplication::palette().color(QPalette::Text).rgb());
  readableOn(light, QApplication::palette(), false);

  // The same icon after a theme change: the dark theme's text colour, not
  // the light one kept.
  QApplication::setPalette(themePalette(true));
  const QColor dark = ink(icon, QIcon::Normal, &alpha);
  CHECK(alpha == 255);
  CHECK(dark.rgb() == QApplication::palette().color(QPalette::Text).rgb());
  CHECK(dark.rgb() != light.rgb());
  readableOn(dark, QApplication::palette(), true);
  // The fixed grey of before would not be.
  CHECK(contrastRatio(QColor(60, 60, 60), themeColor(ColorRole::Surface, true)) < 4.5);

  // A selected row on the accent: the accent's text colour.
  CHECK(ink(icon, QIcon::Selected).rgb() == themeColor(ColorRole::AccentText, true).rgb());
  CHECK(maskIconInk(QIcon::Selected, QApplication::palette()).rgb() ==
        themeColor(ColorRole::AccentText, QApplication::palette()).rgb());
  // A hovered row keeps the text's colour; a disabled one the disabled
  // text's.
  CHECK(ink(icon, QIcon::Active).rgb() == dark.rgb());
  CHECK(ink(icon, QIcon::Disabled).rgb() ==
        QApplication::palette().color(QPalette::Disabled, QPalette::Text).rgb());

  // And back.
  QApplication::setPalette(themePalette(false));
  CHECK(ink(icon, QIcon::Normal).rgb() == light.rgb());
  QApplication::setPalette(before);
}

void sizeTests() {
  const QIcon icon = maskIcon(sampleMask());
  // Fitted into the size asked: the block in the middle half, clear around.
  const QImage small = icon.pixmap(QSize(24, 24), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
  CHECK(small.size() == QSize(24, 24));
  CHECK(small.pixelColor(0, 0).alpha() == 0);
  CHECK(small.pixelColor(23, 23).alpha() == 0);
  CHECK(small.pixelColor(12, 12).alpha() == 255);
  // Sharp on a HiDPI screen: the pixels of the ratio.
  const QPixmap sharp = icon.pixmap(QSize(24, 24), 2.0);
  CHECK(sharp.width() >= 48);
  CHECK(sharp.deviceIndependentSize() == QSizeF(24, 24));
  // No mask, no icon.
  CHECK(maskIcon(QImage()).isNull());
}

} // namespace

int maskIconTests() {
  failures = 0;
  themeTests();
  sizeTests();
  return failures;
}
MITCAD_UNIT_TEST(maskIconTests);
