// SPDX-License-Identifier: MIT
// The top bar's shared caret (mitcad#5008, framework/CompactCaret.hpp), drawn
// by the open designs' list button and the compact project, account and
// assistant indicators: its line is the 6 × 3 px ˅ the indicators drew
// before, from the upper left end through the tip to the upper right end,
// centered where asked; its ink is the window text at alpha 190 (90 on a
// disabled button) in a light and a dark palette; drawn, it marks the tip
// and the two ends in that ink and leaves the room above the caret and its
// open top empty; the painter's pen and brush are as they were.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <QBrush>
#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPalette>
#include <QPen>
#include <QPointF>
#include <QRectF>

#include "framework/CompactCaret.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "compact_caret.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

bool near(const QPointF& a, const QPointF& b) {
  return std::abs(a.x() - b.x()) < 1e-9 && std::abs(a.y() - b.y()) < 1e-9;
}

QPointF point(const QPainterPath& path, int index) {
  const QPainterPath::Element element = path.elementAt(index);
  return QPointF(element.x, element.y);
}

QPalette paletteWithText(const QColor& window, const QColor& text) {
  QPalette palette;
  palette.setColor(QPalette::Window, window);
  palette.setColor(QPalette::WindowText, text);
  return palette;
}

int compactCaretTests() {
  failures = 0;

  // The line: three points, a move and two lines, centered on the point.
  const QPointF center(32, 14);
  const QPainterPath caret = mitcad::compactCaretPath(center);
  CHECK(caret.elementCount() == 3);
  if (caret.elementCount() == 3) {
    CHECK(caret.elementAt(0).isMoveTo());
    CHECK(caret.elementAt(1).isLineTo());
    CHECK(caret.elementAt(2).isLineTo());
    CHECK(near(point(caret, 0), QPointF(29, 12.5)));
    CHECK(near(point(caret, 1), QPointF(32, 15.5)));
    CHECK(near(point(caret, 2), QPointF(35, 12.5)));
  }
  const QRectF bounds = caret.boundingRect();
  CHECK(std::abs(bounds.width() - 6) < 1e-9);
  CHECK(std::abs(bounds.height() - 3) < 1e-9);
  CHECK(near(bounds.center(), center));
  // Elsewhere: the same shape, moved.
  CHECK(near(point(mitcad::compactCaretPath(QPointF(14, 14)), 1), QPointF(14, 15.5)));
  CHECK(mitcad::kCompactCaretRoom == 12);
  CHECK(mitcad::kCompactCaretPen == 1.5);

  // The ink: the palette's window text, quieter; quieter still disabled.
  const QPalette light = paletteWithText(QColor(Qt::white), QColor(Qt::black));
  const QPalette dark = paletteWithText(QColor(Qt::black), QColor(Qt::white));
  for (const QPalette& palette : {light, dark}) {
    const QColor text = palette.color(QPalette::WindowText);
    const QColor ink = mitcad::compactCaretInk(palette);
    CHECK(ink.rgb() == text.rgb());
    CHECK(ink.alpha() == 190);
    const QColor disabled = mitcad::compactCaretInk(palette, false);
    CHECK(disabled.rgb() == text.rgb());
    CHECK(disabled.alpha() == 90);
  }

  // Drawn on a clear image: the tip and the ends are inked, the room above
  // the ends and inside the open top is not; the painter's pen and brush
  // are kept.
  for (const QPalette& palette : {light, dark}) {
    QImage image(28, 28, QImage::Format_ARGB32);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    const QPen pen(QColor(Qt::red), 3);
    const QBrush brush{QColor(Qt::green)};
    painter.setPen(pen);
    painter.setBrush(brush);
    mitcad::paintCompactCaret(painter, palette, QRectF(image.rect()).center());
    CHECK(painter.pen() == pen);
    CHECK(painter.brush() == brush);
    painter.end();
    const QColor text = palette.color(QPalette::WindowText);
    const QColor tip = image.pixelColor(14, 15);
    CHECK(tip.alpha() > 100);
    CHECK(tip.alpha() <= 190);
    CHECK(std::abs(tip.red() - text.red()) <= 3);
    CHECK(image.pixelColor(11, 12).alpha() > 0);
    CHECK(image.pixelColor(16, 12).alpha() > 0);
    // Not filled: the open top between the ends is clear, as are the
    // button's corners and the room well above and below the caret.
    CHECK(image.pixelColor(14, 12).alpha() == 0);
    CHECK(image.pixelColor(14, 8).alpha() == 0);
    CHECK(image.pixelColor(14, 19).alpha() == 0);
    CHECK(image.pixelColor(0, 0).alpha() == 0);
    CHECK(image.pixelColor(27, 27).alpha() == 0);
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(compactCaretTests);
